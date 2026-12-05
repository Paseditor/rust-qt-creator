//! Minimal Win32 helpers for embedding the external QML preview window
//! into the Frame panel (2B). All calls are Windows-only by design.

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::CreateSolidBrush;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EnumWindows, GetWindowLongPtrW, GetWindowRect,
    GetWindowThreadProcessId, IsWindow, IsWindowVisible, RegisterClassW, SetParent,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WS_CAPTION, WS_CHILD, WS_CLIPCHILDREN,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE, WNDCLASSW,
};

const CLASS_NAME: &[u16] = &[
    b'F' as u16,
    b'r' as u16,
    b'a' as u16,
    b'm' as u16,
    b'e' as u16,
    b'P' as u16,
    b'r' as u16,
    b'e' as u16,
    b'v' as u16,
    b'i' as u16,
    b'e' as u16,
    b'w' as u16,
    b'H' as u16,
    b'o' as u16,
    b's' as u16,
    b't' as u16,
    0,
];
const EMPTY: &[u16] = &[0];

static REGISTER: std::sync::Once = std::sync::Once::new();

pub fn frame_hwnd(frame: &eframe::Frame) -> Option<isize> {
    let handle = frame.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(win32.hwnd.get()),
        _ => None,
    }
}

pub fn is_window(hwnd: isize) -> bool {
    unsafe { IsWindow(hwnd as HWND) != 0 }
}

pub fn window_pid(hwnd: isize) -> Option<u32> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd as HWND, &mut pid);
    }
    (pid != 0).then_some(pid)
}

pub fn kill_pid(pid: u32) {
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/T", "/PID", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

pub fn kill_image(name: &str) {
    let _ = std::process::Command::new("taskkill")
        .args(["/F", "/IM", name])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

pub fn create_container(parent: isize, x: i32, y: i32, w: i32, h: i32) -> Option<isize> {
    REGISTER.call_once(|| unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let brush = CreateSolidBrush(0x0017_1818);
        let mut class: WNDCLASSW = std::mem::zeroed();
        class.style = 0;
        class.lpfnWndProc = Some(wndproc);
        class.hInstance = instance;
        class.hbrBackground = brush;
        class.lpszClassName = CLASS_NAME.as_ptr();
        RegisterClassW(&class);
    });

    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let hwnd = CreateWindowExW(
            0,
            CLASS_NAME.as_ptr(),
            EMPTY.as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            x,
            y,
            w,
            h,
            parent as HWND,
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );
        (!hwnd.is_null()).then_some(hwnd as isize)
    }
}

pub fn embed(app: isize, container: isize, w: i32, h: i32) {
    unsafe {
        let app_hwnd = app as HWND;
        let style = GetWindowLongPtrW(app_hwnd, GWL_STYLE) as u32;
        let style = (style
            & !(WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX))
            | WS_CHILD
            | WS_VISIBLE
            | WS_CLIPCHILDREN;
        SetParent(app_hwnd, container as HWND);
        SetWindowLongPtrW(app_hwnd, GWL_STYLE, style as isize);
        SetWindowPos(
            app_hwnd,
            std::ptr::null_mut(),
            0,
            0,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
        );
    }
}

pub fn detach(app: isize) {
    unsafe {
        ShowWindow(app as HWND, SW_HIDE);
        SetParent(app as HWND, std::ptr::null_mut());
    }
}

pub fn set_rect(hwnd: isize, x: i32, y: i32, w: i32, h: i32, visible: bool) {
    unsafe {
        let flags = SWP_NOZORDER
            | SWP_NOACTIVATE
            | if visible { SWP_SHOWWINDOW } else { 0 };
        SetWindowPos(
            hwnd as HWND,
            std::ptr::null_mut(),
            x,
            y,
            w.max(1),
            h.max(1),
            flags,
        );
    }
}

pub fn show(hwnd: isize, visible: bool) {
    unsafe {
        ShowWindow(hwnd as HWND, if visible { SW_SHOW } else { SW_HIDE });
    }
}

pub fn destroy(hwnd: isize) {
    unsafe {
        DestroyWindow(hwnd as HWND);
    }
}

/// Find the largest visible top-level window owned by `process_name`
/// (for example `CiR_gnss.exe` or `qml.exe`).
pub fn find_window(process_name: &str) -> Option<isize> {
    let mut ctx = FindCtx {
        name: process_name.to_owned(),
        best: 0,
        area: 0,
    };
    unsafe {
        EnumWindows(Some(enum_window), &mut ctx as *mut _ as LPARAM);
    }
    (ctx.best != 0).then_some(ctx.best)
}

struct FindCtx {
    name: String,
    best: isize,
    area: i64,
}

unsafe extern "system" fn enum_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam as *mut FindCtx);
    if IsWindowVisible(hwnd) == 0 {
        return 1;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return 1;
    }
    let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
    if process.is_null() {
        return 1;
    }
    let mut buffer = [0u16; 1024];
    let mut size = buffer.len() as u32;
    let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size);
    windows_sys::Win32::Foundation::CloseHandle(process);
    if ok == 0 {
        return 1;
    }
    let path = String::from_utf16_lossy(&buffer[..size as usize]);
    let name = path.rsplit('\\').next().unwrap_or(&path);
    if !name.eq_ignore_ascii_case(&ctx.name) {
        return 1;
    }
    let mut rect: RECT = std::mem::zeroed();
    if GetWindowRect(hwnd, &mut rect) != 0 {
        let area = (rect.right - rect.left) as i64 * (rect.bottom - rect.top) as i64;
        if area > ctx.area {
            ctx.area = area;
            ctx.best = hwnd as isize;
        }
    }
    1
}

unsafe extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_process_has_no_window() {
        assert!(find_window("frame-definitely-missing.exe").is_none());
    }
}
