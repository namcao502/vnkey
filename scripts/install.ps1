# VnKey installer. Run in PowerShell:
#   irm https://github.com/namcao502/vnkey/releases/latest/download/install.ps1 | iex
# Installs for the current user (no admin) into %LOCALAPPDATA%\Programs\VnKey, adds a Start
# menu shortcut, starts VnKey with Windows and registers it in "Apps & features".
# ASCII only: text piped through "irm | iex" may be decoded with the wrong code page.

& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5 downloads very slowly while drawing a progress bar.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $base = 'https://github.com/namcao502/vnkey/releases/latest/download'
    $zipName = 'VnKey-windows-x64.zip'
    $installDir = Join-Path $env:LOCALAPPDATA 'Programs\VnKey'
    $exe = Join-Path $installDir 'vnkey-win.exe'
    $temp = Join-Path ([IO.Path]::GetTempPath()) ('vnkey-install-' + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $temp | Out-Null

    try {
        Write-Host 'Downloading VnKey...'
        Invoke-WebRequest "$base/$zipName" -OutFile "$temp\$zipName" -UseBasicParsing
        Invoke-WebRequest "$base/SHA256SUMS.txt" -OutFile "$temp\SHA256SUMS.txt" -UseBasicParsing
        $expected = Get-Content "$temp\SHA256SUMS.txt" |
            Where-Object { ($_ -split '\s+')[1] -eq $zipName } |
            ForEach-Object { ($_ -split '\s+')[0] } | Select-Object -First 1
        $actual = (Get-FileHash "$temp\$zipName" -Algorithm SHA256).Hash
        if (-not $expected -or $actual -ne $expected) {
            throw "Checksum mismatch for $zipName (expected '$expected', got '$actual'). Nothing was installed."
        }

        # A running copy locks its exe files.
        Get-Process vnkey-win, vnkey-settings -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 500
        New-Item -ItemType Directory -Force $installDir | Out-Null
        Expand-Archive "$temp\$zipName" -DestinationPath $installDir -Force
        Get-ChildItem $installDir -Filter '*.old' | Remove-Item -Force -ErrorAction SilentlyContinue
        # 0.1.0 shipped a separate settings window; it is gone since 0.1.1.
        Remove-Item -Force (Join-Path $installDir 'vnkey-settings.exe') -ErrorAction SilentlyContinue
        $version = Get-Content (Join-Path $installDir 'VERSION.txt') -ErrorAction SilentlyContinue | Select-Object -First 1

        $shell = New-Object -ComObject WScript.Shell
        $shortcut = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'VnKey.lnk'))
        $shortcut.TargetPath = $exe
        $shortcut.WorkingDirectory = $installDir
        $shortcut.IconLocation = "$exe,0"
        $shortcut.Description = 'VnKey - Vietnamese input'
        $shortcut.Save()
        # Drop cached icons: a shortcut from an older install may still show the generic exe icon.
        Start-Process -WindowStyle Hidden "$env:SystemRoot\System32\ie4uinit.exe" -ArgumentList '-show' -ErrorAction SilentlyContinue

        Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name VnKey -Value "`"$exe`""

        $uninstallKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VnKey'
        New-Item -Force $uninstallKey | Out-Null
        $uninstall = "powershell.exe -NoProfile -ExecutionPolicy Bypass -File `"$installDir\uninstall.ps1`""
        Set-ItemProperty $uninstallKey -Name DisplayName -Value 'VnKey'
        Set-ItemProperty $uninstallKey -Name DisplayVersion -Value "$version"
        Set-ItemProperty $uninstallKey -Name Publisher -Value 'namcao502'
        Set-ItemProperty $uninstallKey -Name InstallLocation -Value $installDir
        Set-ItemProperty $uninstallKey -Name DisplayIcon -Value $exe
        Set-ItemProperty $uninstallKey -Name UninstallString -Value $uninstall
        Set-ItemProperty $uninstallKey -Name NoModify -Value 1 -Type DWord
        Set-ItemProperty $uninstallKey -Name NoRepair -Value 1 -Type DWord

        Start-Process $exe
        Write-Host "VnKey $version installed to $installDir and started. Look for the V icon in the tray."
    } finally {
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }
}
