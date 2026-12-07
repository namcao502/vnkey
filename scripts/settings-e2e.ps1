# End-to-end check of the settings window driving the tray app, through UI Automation only:
# open from tray menu, excluded apps (add/remove), hotkey Alt+Z, autostart switch.
# Typing checks reuse e2e.ps1 against the running tray app. Restores config.json and Run.
# Usage: powershell -File scripts\settings-e2e.ps1 -Bin target\release
param([Parameter(Mandatory = $true)][string]$Bin)
$ErrorActionPreference = 'Stop'
# Refuse to run next to a VnKey the user is using: the test would drive that copy instead
# and overwrite its settings.
if (Get-Process vnkey-win, vnkey-settings -ErrorAction SilentlyContinue) {
    throw 'VnKey is already running. Quit it (tray menu > Thoat) before running this test.'
}
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -Name Win -Namespace SetE2e -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern System.IntPtr FindWindow(string cls, string title);
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hwnd, uint msg, System.IntPtr w, System.IntPtr l);
'@
$ae = [System.Windows.Automation.AutomationElement]
$scope = [System.Windows.Automation.TreeScope]
$all = [System.Windows.Automation.Condition]::TrueCondition
$configPath = Join-Path $env:APPDATA 'VnKey\config.json'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$configBackup = if (Test-Path $configPath) { Get-Content -Raw $configPath } else { $null }
$runBackup = (Get-ItemProperty $runKey -ErrorAction SilentlyContinue).VnKey
$e2e = Join-Path $PSScriptRoot 'e2e.ps1'

function Read-Config { Get-Content -Raw $configPath | ConvertFrom-Json }
# The settings window holds the foreground; minimize it so the typing window can take it.
function Type-Cases([string[]]$cases) {
    $state = $window.GetCurrentPattern([System.Windows.Automation.WindowPattern]::Pattern)
    $state.SetWindowVisualState([System.Windows.Automation.WindowVisualState]::Minimized)
    Start-Sleep -Milliseconds 400
    powershell -NoProfile -ExecutionPolicy Bypass -File $e2e -NoLaunch -Cases ($cases -join '|') | ForEach-Object { "    $_" }
    $state.SetWindowVisualState([System.Windows.Automation.WindowVisualState]::Normal)
    Start-Sleep -Milliseconds 400
}
function Find-In($root, $name, $type) {
    $root.FindAll($scope::Descendants, $all) |
        Where-Object { $_.Current.Name -eq $name -and ($null -eq $type -or $_.Current.ControlType -eq $type) } |
        Select-Object -First 1
}
function Invoke-El($el) { $el.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke(); Start-Sleep -Milliseconds 500 }
function Process-Windows($id) {
    $byProcess = New-Object System.Windows.Automation.PropertyCondition ($ae::ProcessIdProperty), $id
    $ae::RootElement.FindAll($scope::Children, $byProcess)
}

$tray = $null
try {
    $tray = Start-Process -FilePath (Join-Path $Bin 'vnkey-win.exe') -PassThru
    Start-Sleep -Milliseconds 1000
    $hwnd = [SetE2e.Win]::FindWindow('VnKeyTrayWindow', 'VnKeyTrayWindow')

    # 1. Open the settings window from the tray menu.
    [void][SetE2e.Win]::PostMessage($hwnd, 0x8001, [IntPtr]::Zero, [IntPtr]0x205)
    Start-Sleep -Milliseconds 600
    # Pick 'Cài đặt...' with key messages posted to the menu window itself: they go only to
    # that menu's modal loop, never to another app. Items: Tiếng Việt, tone, autostart, Kiểm tra cập nhật, Cài đặt.
    $menuClass = New-Object System.Windows.Automation.PropertyCondition ($ae::ClassNameProperty), '#32768'
    $menu = $ae::RootElement.FindAll($scope::Children, $menuClass) |
        Where-Object { $_.Current.ProcessId -eq $tray.Id -and -not $_.Current.IsOffscreen } | Select-Object -First 1
    $menuHwnd = [IntPtr]$menu.Current.NativeWindowHandle
    foreach ($vk in 0x28, 0x28, 0x28, 0x28, 0x28, 0x0D) {
        [void][SetE2e.Win]::PostMessage($menuHwnd, 0x100, [IntPtr]$vk, [IntPtr]::Zero)
        Start-Sleep -Milliseconds 150
    }
    $window = $null
    for ($i = 0; $i -lt 40 -and $null -eq $window; $i++) {
        Start-Sleep -Milliseconds 250
        $window = Get-Process vnkey-settings -ErrorAction SilentlyContinue | ForEach-Object { Process-Windows $_.Id } |
            Where-Object { $_.Current.Name -eq 'Cài đặt VnKey' } | Select-Object -First 1
    }
    "1. settings opened from tray menu: $($null -ne $window)"

    # 2. Excluded apps: the e2e typing window runs in powershell.exe.
    Invoke-El (Find-In $window 'Ứng dụng loại trừ' ([System.Windows.Automation.ControlType]::Button))
    $edit = Find-In $window 'Tên ứng dụng cần loại trừ' ([System.Windows.Automation.ControlType]::Edit)
    $edit.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('PowerShell.exe')
    Invoke-El (Find-In $window 'Thêm' ([System.Windows.Automation.ControlType]::Button))
    "2a. config excluded_apps after add: $((Read-Config).excluded_apps -join ',')"
    Type-Cases @('vieejt ')
    $listItem = Find-In $window 'powershell.exe' ([System.Windows.Automation.ControlType]::ListItem)
    $listItem.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    Start-Sleep -Milliseconds 300
    Invoke-El (Find-In $window 'Xóa ứng dụng đã chọn' ([System.Windows.Automation.ControlType]::Button))
    "2b. config excluded_apps after remove: '$((Read-Config).excluded_apps -join ',')'"
    Type-Cases @('vieejt ')

    # 3. Hotkey: choose Alt + Z in the combo box.
    Invoke-El (Find-In $window 'Chung' ([System.Windows.Automation.ControlType]::Button))
    $combo = Find-In $window 'Phím tắt bật/tắt tiếng Việt' ([System.Windows.Automation.ControlType]::ComboBox)
    # UIA selection of a Slint combo item does not fire 'selected'; a Down key on the
    # focused combo does. Posted to the settings window only, so nothing else receives it.
    $combo.SetFocus(); Start-Sleep -Milliseconds 300
    $settingsHwnd = [IntPtr]$window.Current.NativeWindowHandle
    [void][SetE2e.Win]::PostMessage($settingsHwnd, 0x100, [IntPtr]0x28, [IntPtr]0x00500001)
    [void][SetE2e.Win]::PostMessage($settingsHwnd, 0x101, [IntPtr]0x28, [IntPtr]0xC0500001)
    Start-Sleep -Milliseconds 600
    "3. config toggle_hotkey: $((Read-Config).toggle_hotkey)"
    # Expected: viet, off after Alt+Z, on after Alt+Z, Ctrl+Shift ignored.
    Type-Cases @('vieejt ', '@vieejt ', '@vieejt ', '#vieejt ')

    # 4. Autostart switch registers the tray exe, not the settings exe.
    $switch = Find-In $window 'Khởi động cùng Windows' ([System.Windows.Automation.ControlType]::Button)
    $toggle = $switch.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle(); Start-Sleep -Milliseconds 500
    "4a. Run value after switch on: $((Get-ItemProperty $runKey).VnKey)"
    $toggle.Toggle(); Start-Sleep -Milliseconds 500
    "4b. Run value after switch off: '$((Get-ItemProperty $runKey).VnKey)'"
} finally {
    Get-Process vnkey-settings -ErrorAction SilentlyContinue | Stop-Process -Force
    if ($tray -and -not $tray.HasExited) { Stop-Process -Id $tray.Id -Force }
    if ($null -eq $configBackup) { Remove-Item -Force -ErrorAction SilentlyContinue $configPath }
    else { [System.IO.File]::WriteAllText($configPath, $configBackup) }
    if ($null -eq $runBackup) { Remove-ItemProperty $runKey -Name VnKey -ErrorAction SilentlyContinue }
    else { Set-ItemProperty $runKey -Name VnKey -Value $runBackup }
}
