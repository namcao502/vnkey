# Opens the settings window, visits every page through UI Automation and saves a screenshot
# of each, so the UI can be reviewed without clicking around. Sends no keystrokes.
# Usage: powershell -File scripts\settings-preview.ps1 -Exe target\debug\vnkey-settings.exe -OutDir target\settings-preview
param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$OutDir
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Name Win -Namespace Preview -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hwnd);
'@
[void][Preview.Win]::SetProcessDPIAware()
New-Item -ItemType Directory -Force $OutDir | Out-Null
$ae = [System.Windows.Automation.AutomationElement]

$proc = Start-Process -FilePath $Exe -PassThru
try {
    $window = $null
    for ($i = 0; $i -lt 50 -and $null -eq $window; $i++) {
        Start-Sleep -Milliseconds 200
        # Not MainWindowHandle: winit also owns a hidden 'Winit Thread Event Target' window.
        $byProcess = New-Object System.Windows.Automation.PropertyCondition ($ae::ProcessIdProperty), $proc.Id
        $window = $ae::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $byProcess) |
            Where-Object { $_.Current.Name -eq 'Cài đặt VnKey' } | Select-Object -First 1
    }
    if ($null -eq $window) { throw "settings window did not appear" }
    "window title: $($window.Current.Name)"
    [void][Preview.Win]::SetForegroundWindow([IntPtr]$window.Current.NativeWindowHandle)
    Start-Sleep -Milliseconds 500

    $pages = @('Chung', 'Bộ gõ', 'Ứng dụng loại trừ', 'Giới thiệu')
    for ($p = 0; $p -lt $pages.Count; $p++) {
        $byName = New-Object System.Windows.Automation.PropertyCondition ($ae::NameProperty), $pages[$p]
        $nav = $window.FindAll([System.Windows.Automation.TreeScope]::Descendants, $byName) |
            Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Button } |
            Select-Object -First 1
        if ($null -eq $nav) { "page '$($pages[$p])': nav item not found"; continue }
        $nav.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 400
        $r = $window.Current.BoundingRectangle
        $bmp = New-Object System.Drawing.Bitmap ([int]$r.Width), ([int]$r.Height)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen([int]$r.X, [int]$r.Y, 0, 0, $bmp.Size)
        $bmp.Save((Join-Path $OutDir "page-$p.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $g.Dispose(); $bmp.Dispose()
        "page '$($pages[$p])': saved page-$p.png"
    }
} finally {
    if (-not $proc.HasExited) { Stop-Process -Id $proc.Id -Force }
}
