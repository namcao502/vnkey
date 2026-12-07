# Removes VnKey for the current user; run from "Apps & features" or directly.
# Settings in %APPDATA%\VnKey are kept unless -RemoveSettings is given. ASCII only.
param([switch]$RemoveSettings)

$installDir = $PSScriptRoot
Get-Process vnkey-win, vnkey-settings -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name VnKey -ErrorAction SilentlyContinue
Remove-Item -Force (Join-Path ([Environment]::GetFolderPath('Programs')) 'VnKey.lnk') -ErrorAction SilentlyContinue
Remove-Item -Recurse -Force 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\VnKey' -ErrorAction SilentlyContinue
if ($RemoveSettings) {
    Remove-Item -Recurse -Force (Join-Path $env:APPDATA 'VnKey') -ErrorAction SilentlyContinue
}
# This script lives in the folder being removed, so a detached cmd deletes it after we exit.
Start-Process cmd.exe -ArgumentList "/c timeout /t 2 /nobreak >nul & rmdir /s /q `"$installDir`"" -WindowStyle Hidden
Write-Host 'VnKey has been removed.'
