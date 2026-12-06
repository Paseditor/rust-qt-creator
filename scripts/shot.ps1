param(
    [string]$Out = "shot.png",
    [switch]$Project,
    [string]$ProjectPath = "",
    [string]$Mode = "",
    [switch]$ClickStart,
    [int]$ClickX = -1,
    [int]$ClickY = -1,
    [int]$WaitMs = 900,
    [int]$Click2X = -1,
    [int]$Click2Y = -1,
    [int]$Wait2Ms = 900,
    [int]$Click3X = -1,
    [int]$Click3Y = -1,
    [int]$Wait3Ms = 900,
    [int]$DragX1 = -1,
    [int]$DragY1 = -1,
    [int]$DragX2 = -1,
    [int]$DragY2 = -1,
    [string]$Type = "",
    [string]$ErrorLog = ""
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

if ($ProjectPath -ne "") { $env:FRAME_OPEN_PROJECT = $ProjectPath }
elseif ($Project) { $env:FRAME_OPEN_PROJECT = "1" }
else { Remove-Item Env:FRAME_OPEN_PROJECT -ErrorAction SilentlyContinue }
if ($Mode -ne "") { $env:FRAME_MODE = $Mode } else { Remove-Item Env:FRAME_MODE -ErrorAction SilentlyContinue }

if ($ErrorLog -ne "") {
    Remove-Item $ErrorLog -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath "$PSScriptRoot\..\target\debug\frame.exe" -PassThru -RedirectStandardError $ErrorLog
} else {
    $p = Start-Process -FilePath "$PSScriptRoot\..\target\debug\frame.exe" -PassThru
}
$h = [IntPtr]::Zero
for ($i = 0; $i -lt 60; $i++) {
    Start-Sleep -Milliseconds 250
    $p.Refresh()
    if ($p.HasExited) { throw "Frame завершился с кодом $($p.ExitCode)" }
    if ($p.MainWindowHandle -ne 0) {
        $probe = New-Object WinShot+RECT
        [WinShot]::GetClientRect($p.MainWindowHandle, [ref]$probe) | Out-Null
        if (($probe.Right - $probe.Left) -gt 100 -and ($probe.Bottom - $probe.Top) -gt 100) {
            $h = $p.MainWindowHandle
            break
        }
    }
}
if ($h -eq [IntPtr]::Zero) { throw "Не дождались окна Frame" }
Start-Sleep -Milliseconds 900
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

if ($ClickX -ge 0 -and $ClickY -ge 0) {
    $cp = New-Object WinShot+POINT
    $cp.X = $ClickX; $cp.Y = $ClickY
    [WinShot]::ClientToScreen($h, [ref]$cp) | Out-Null
    [WinShot]::SetCursorPos($cp.X, $cp.Y) | Out-Null
    [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds $WaitMs
}

if ($Click2X -ge 0 -and $Click2Y -ge 0) {
    [WinShot]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 200
    $cp2 = New-Object WinShot+POINT
    $cp2.X = $Click2X; $cp2.Y = $Click2Y
    [WinShot]::ClientToScreen($h, [ref]$cp2) | Out-Null
    [WinShot]::SetCursorPos($cp2.X, $cp2.Y) | Out-Null
    [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds $Wait2Ms
}

if ($Click3X -ge 0 -and $Click3Y -ge 0) {
    [WinShot]::SetForegroundWindow($h) | Out-Null
    Start-Sleep -Milliseconds 200
    $cp3 = New-Object WinShot+POINT
    $cp3.X = $Click3X; $cp3.Y = $Click3Y
    [WinShot]::ClientToScreen($h, [ref]$cp3) | Out-Null
    [WinShot]::SetCursorPos($cp3.X, $cp3.Y) | Out-Null
    [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 80
    [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds $Wait3Ms
}

if ($Type -ne "") {
    Add-Type -AssemblyName System.Windows.Forms
    [System.Windows.Forms.SendKeys]::SendWait($Type)
    Start-Sleep -Milliseconds 700
}

if ($DragX1 -ge 0 -and $DragY1 -ge 0 -and $DragX2 -ge 0 -and $DragY2 -ge 0) {
    $a = New-Object WinShot+POINT
    $a.X = $DragX1; $a.Y = $DragY1
    [WinShot]::ClientToScreen($h, [ref]$a) | Out-Null
    $b = New-Object WinShot+POINT
    $b.X = $DragX2; $b.Y = $DragY2
    [WinShot]::ClientToScreen($h, [ref]$b) | Out-Null
    [WinShot]::SetCursorPos($a.X, $a.Y) | Out-Null
    Start-Sleep -Milliseconds 150
    [WinShot]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
    for ($i = 1; $i -le 12; $i++) {
        $x = [int]($a.X + ($b.X - $a.X) * $i / 12)
        $y = [int]($a.Y + ($b.Y - $a.Y) * $i / 12)
        [WinShot]::SetCursorPos($x, $y) | Out-Null
        Start-Sleep -Milliseconds 30
    }
    [WinShot]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 800
}

$cr = New-Object WinShot+RECT
[WinShot]::GetClientRect($h, [ref]$cr) | Out-Null
$pt = New-Object WinShot+POINT
$pt.X = 0; $pt.Y = 0
[WinShot]::ClientToScreen($h, [ref]$pt) | Out-Null
$w = $cr.Right - $cr.Left
$hh = $cr.Bottom - $cr.Top
Write-Output "h=$h client=$($cr.Left),$($cr.Top),$($cr.Right),$($cr.Bottom) screen=$($pt.X),$($pt.Y) size=${w}x${hh}"

$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($pt.X, $pt.Y, 0, 0, $bmp.Size)
$bmp.Save($Out, [System.Drawing.Imaging.ImageFormat]::Png)
$g.Dispose(); $bmp.Dispose()
Stop-Process -Id $p.Id -Force
Write-Output "saved $Out ($w x $hh)"
