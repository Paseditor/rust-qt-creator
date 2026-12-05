param(
    [string]$Out = "shot.png",
    [switch]$Project,
    [string]$Mode = "",
    [switch]$ClickStart
)

Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinShot {
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT lpRect);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT lpPoint);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, UIntPtr dwExtraInfo);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
}
"@
Add-Type -AssemblyName System.Drawing

if ($Project) { $env:FRAME_OPEN_PROJECT = "1" } else { Remove-Item Env:FRAME_OPEN_PROJECT -ErrorAction SilentlyContinue }
if ($Mode -ne "") { $env:FRAME_MODE = $Mode } else { Remove-Item Env:FRAME_MODE -ErrorAction SilentlyContinue }

$p = Start-Process -FilePath "$PSScriptRoot\..\target\debug\frame.exe" -PassThru
Start-Sleep -Seconds 3
$p.Refresh()
$h = $p.MainWindowHandle
[WinShot]::ShowWindow($h, 9) | Out-Null
[WinShot]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0045) | Out-Null
[WinShot]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 700

if ($ClickStart) {
    $cp = New-Object WinShot+POINT
    $cp.X = 660; $cp.Y = 458
    [WinShot]::ClientToScreen($h, [ref]$cp) | Out-Null
    [WinShot]::SetCursorPos($cp.X, $cp.Y) | Out-Null
    [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 900
}

$cr = New-Object WinShot+RECT
[WinShot]::GetClientRect($h, [ref]$cr) | Out-Null
$pt = New-Object WinShot+POINT
$pt.X = 0; $pt.Y = 0
[WinShot]::ClientToScreen($h, [ref]$pt) | Out-Null
$w = $cr.Right - $cr.Left
$hh = $cr.Bottom - $cr.Top

$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Stop-Process -Id $p.Id -Force
Write-Output "saved $Out ($w x $hh)"
