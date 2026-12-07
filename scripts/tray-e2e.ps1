# End-to-end check of the tray app: single instance, click toggle + config.json,
# menu (autostart on/off, exit) and screenshots of the icon and menu.
# Restores config.json and the Run registry value afterwards.
# Usage: powershell -File scripts\tray-e2e.ps1 -Exe target\release\vnkey-win.exe -OutDir target\tray-e2e
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = 'Stop'
# Refuse to run next to a VnKey the user is using: the test would drive that copy instead
# and overwrite its settings.
if (Get-Process vnkey-win, vnkey-settings -ErrorAction SilentlyContinue) {
    throw 'VnKey is already running. Quit it (tray menu > Thoat) before running this test.'
}
Add-Type -AssemblyName System.Drawing, System.Windows.Forms, UIAutomationClient, UIAutomationTypes
Add-Type -Name Win -Namespace TrayE2e -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
'@
[void][TrayE2e.Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $OutDir | Out-Null

$configPath = Join-Path $env:APPDATA 'VnKey\config.json'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$configBackup = if (Test-Path $configPath) { Get-Content -Raw $configPath } else { $null }
$runBackup = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).VnKey

$WM_TRAY = 0x8001; $WM_LBUTTONUP = 0x202; $WM_RBUTTONUP = 0x205
function Send-Tray($hwnd, $mouse) { [void][TrayE2e.Win]::PostMessage($hwnd, $WM_TRAY, [IntPtr]::Zero, [IntPtr]$mouse) }
function Save-Shot($name, $x, $y, $w, $h) {
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($x, $y, 0, 0, $bmp.Size)
    $bmp.Save((Join-Path $OutDir "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
# Opens the tray menu and picks item number $index (separators skipped: 1 Tieng Viet, 2 tone,
# 3 autostart, 4 check updates, 5 settings, 6 exit) with key messages posted to the menu window itself, so no
# keystroke can reach another app. UIA cannot be used: it often sees the menu with no items.
function Pick-MenuItem($hwnd, $index, $shot) {
    Send-Tray $hwnd $WM_RBUTTONUP
    Start-Sleep -Milliseconds 600
    $root = [System.Windows.Automation.AutomationElement]::RootElement
    $menuClass = New-Object System.Windows.Automation.PropertyCondition ([System.Windows.Automation.AutomationElement]::ClassNameProperty), '#32768'
    $menu = $root.FindAll([System.Windows.Automation.TreeScope]::Children, $menuClass) |
        Where-Object { $_.Current.ProcessId -eq $first.Id -and -not $_.Current.IsOffscreen } | Select-Object -First 1
    if ($null -eq $menu) { throw "tray menu did not open" }
    $r = $menu.Current.BoundingRectangle
    if ($shot) { Save-Shot $shot ([int]$r.X - 20) ([int]$r.Y - 20) ([int]$r.Width + 40) ([int]$r.Height + 40) }
    $menuHwnd = [IntPtr]$menu.Current.NativeWindowHandle
    $keys = @(0x28) * $index + @(0x0D)
    foreach ($vk in $keys) {
        [void][TrayE2e.Win]::PostMessage($menuHwnd, 0x100, [IntPtr]$vk, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    }
    Start-Sleep -Milliseconds 500
}
function Read-Config { (Get-Content -Raw $configPath | ConvertFrom-Json) }

$first = $null
try {
    $first = Start-Process -FilePath $Exe -PassThru
    Start-Sleep -Milliseconds 1000
    $hwnd = [TrayE2e.Win]::FindWindow('VnKeyTrayWindow', 'VnKeyTrayWindow')
    "tray window found: $($hwnd -ne [IntPtr]::Zero)"

    $second = Start-Process -FilePath $Exe -PassThru
    Start-Sleep -Milliseconds 1000
    $second.Refresh()
    "second instance blocked: $($second.MainWindowTitle -eq 'VnKey') (dialog title '$($second.MainWindowTitle)')"
    Stop-Process -Id $second.Id -Force -ErrorAction SilentlyContinue
    "first instance still running: $(-not $first.HasExited)"

    Send-Tray $hwnd $WM_LBUTTONUP; Start-Sleep -Milliseconds 400
    "after click 1: vietnamese=$((Read-Config).vietnamese)"
    $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    Save-Shot 'tray-off' ($screen.Width - 500) ($screen.Height - 60) 500 60
    Send-Tray $hwnd $WM_LBUTTONUP; Start-Sleep -Milliseconds 400
    "after click 2: vietnamese=$((Read-Config).vietnamese)"
    Save-Shot 'tray-on' ($screen.Width - 500) ($screen.Height - 60) 500 60

    Pick-MenuItem $hwnd 3 'menu'
    "autostart after menu: $(((Get-ItemProperty $runKey).VnKey))"
    Pick-MenuItem $hwnd 3
    "autostart after second menu: '$(((Get-ItemProperty $runKey).VnKey))'"

    Pick-MenuItem $hwnd 2
    "new tone after menu: $((Read-Config).new_tone_style)"
    Pick-MenuItem $hwnd 2
    "new tone after second menu: $((Read-Config).new_tone_style)"

    Pick-MenuItem $hwnd 6
    Start-Sleep -Milliseconds 500
    $first.Refresh()
    "exited via menu: $($first.HasExited)"
} finally {
    if ($first -and -not $first.HasExited) { Stop-Process -Id $first.Id -Force }
    if ($null -eq $configBackup) { Remove-Item -Force -ErrorAction SilentlyContinue $configPath }
    else { [System.IO.File]::WriteAllText($configPath, $configBackup) }
    if ($null -eq $runBackup) { Remove-ItemProperty $runKey -Name VnKey -ErrorAction SilentlyContinue }
    else { Set-ItemProperty $runKey -Name VnKey -Value $runBackup }
}
