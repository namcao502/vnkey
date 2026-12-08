# End-to-end smoke test: types raw keys into a WinForms TextBox while vnkey-win runs,
# then prints what the TextBox actually received.
# Usage: powershell -File scripts\e2e.ps1 -Exe target\debug\vnkey-win.exe [-Cases 'a |b '] [-NoLaunch]
#   -NoLaunch  test the VnKey that is already running instead of starting $Exe
#   -Autocomplete  the TextBox appends a selected suggestion, like a browser address bar
# In a case, '#' presses Ctrl+Shift (the toggle hotkey), '<' Backspace and '!' Esc.
param(
    [string]$Exe,
    # Cases separated by '|': powershell -File cannot pass an array.
    [string]$Cases,
    [switch]$NoLaunch,
    [switch]$Autocomplete
)

Add-Type -AssemblyName System.Windows.Forms
Add-Type -Name Win -Namespace E2e -MemberDefinition @'
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
'@

function Send-CtrlShift {
    $keyUp = 2
    [E2e.Win]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
    [E2e.Win]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
    [E2e.Win]::keybd_event(0x10, 0, $keyUp, [UIntPtr]::Zero)
    [E2e.Win]::keybd_event(0x11, 0, $keyUp, [UIntPtr]::Zero)
}

# Not $cases: PowerShell names are case-insensitive, and [string]$Cases would re-join the split.
$caseList = if ($Cases) { $Cases -split '\|' } else { @(
    'tieengs vieetj ', 'nguwowif ', 'dduwowngf ', 'hoafn ', 'muaw ', 'class ', 'with a[0] ', 'ww w ',
    'Vieejt Nam ',
    # Words that are not Vietnamese come back as typed.
    'analysis ', 'awesome ', 'cofffee ', 'mapss ', 'before ', 'user ', 'thuowr ',
    'text ', 'things ', 'necessary ',
    # UniKey-style shortcuts: one w for "uo", "oeo".
    'nguwoif ', 'ngoeof ',
    # Esc puts back the keys of a word that is also Vietnamese.
    'mix! ',
    # Backspace over the space resumes the previous word.
    'this <f ',
    # Off after one Ctrl+Shift, back on after the second.
    '#Vieejt ', '#Vieejt '
) }

$proc = $null
$configPath = Join-Path $env:APPDATA 'VnKey\config.json'
$configBackup = $null
if (-not $NoLaunch) {
    if (Get-Process vnkey-win, vnkey-settings -ErrorAction SilentlyContinue) {
        throw 'VnKey is already running. Quit it (tray menu > Thoat) before running this test.'
    }
    # Ctrl+Shift in the cases rewrites config.json; put the user's copy back afterwards.
    if (Test-Path $configPath) { $configBackup = [System.IO.File]::ReadAllText($configPath) }
    $proc = Start-Process -FilePath $Exe -PassThru -WindowStyle Minimized
    Start-Sleep -Milliseconds 800
}

$form = New-Object System.Windows.Forms.Form
$form.TopMost = $true
$box = New-Object System.Windows.Forms.TextBox
$box.Dock = 'Fill'
if ($Autocomplete) {
    $box.AutoCompleteMode = 'Append'
    $box.AutoCompleteSource = 'CustomSource'
    $box.AutoCompleteCustomSource.AddRange([string[]]@('maps.google.com', 'example.com'))
}
$form.Controls.Add($box)
$results = New-Object System.Collections.Generic.List[string]

$form.Add_Shown({
    $form.Activate()
    $box.Focus()
    foreach ($case in $caseList) {
        $deadline = (Get-Date).AddSeconds(3)
        do {
            $form.Activate()
            $box.Focus()
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 100
            $isForeground = [E2e.Win]::GetForegroundWindow() -eq $form.Handle
        } while (-not $isForeground -and (Get-Date) -lt $deadline)
        if (-not ($isForeground -and $box.Focused)) {
            # Never send keys to whatever other window has focus.
            $results.Add("$($case.Trim()) => SKIPPED (test window lost focus)")
            continue
        }
        $box.Clear()
        foreach ($ch in $case.ToCharArray()) {
            # Escape SendKeys meta characters such as [ ] { }.
            if ($ch -eq '#') {
                Send-CtrlShift
            } elseif ($ch -eq '<') {
                [System.Windows.Forms.SendKeys]::SendWait('{BACKSPACE}')
            } elseif ($ch -eq '!') {
                [System.Windows.Forms.SendKeys]::SendWait('{ESC}')
            } else {
                $key = if ('[]{}+^%~()'.Contains($ch)) { "{$ch}" } else { "$ch" }
                [System.Windows.Forms.SendKeys]::SendWait($key)
            }
            Start-Sleep -Milliseconds 30
            [System.Windows.Forms.Application]::DoEvents()
        }
        Start-Sleep -Milliseconds 150
        [System.Windows.Forms.Application]::DoEvents()
        $results.Add("$($case.Trim()) => $($box.Text.Trim())")
    }
    $form.Close()
})

[void]$form.ShowDialog()
if ($proc) {
    Stop-Process -Id $proc.Id -Force
    if ($null -eq $configBackup) { Remove-Item -Force -ErrorAction SilentlyContinue $configPath }
    else { [System.IO.File]::WriteAllText($configPath, $configBackup) }
}

$out = [Console]::OutputEncoding
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$results | ForEach-Object { Write-Output $_ }
[Console]::OutputEncoding = $out
