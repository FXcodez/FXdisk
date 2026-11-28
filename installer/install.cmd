@echo off
setlocal enabledelayedexpansion
set "INSTALL_DIR=%ProgramFiles%\FXdesignz\FXdisk"
echo Installing FXdisk 1.1.0 to "%INSTALL_DIR%"...

if not exist "%INSTALL_DIR%" mkdir "%INSTALL_DIR%"
if not exist "%INSTALL_DIR%\docs\assets" mkdir "%INSTALL_DIR%\docs\assets"

copy /Y "%~dp0fxdisk.exe" "%INSTALL_DIR%\fxdisk.exe" >nul
copy /Y "%~dp0help.html" "%INSTALL_DIR%\docs\help.html" >nul
copy /Y "%~dp0FXdisk_rev.png" "%INSTALL_DIR%\docs\assets\FXdisk_rev.png" >nul
copy /Y "%~dp0FXdisk.png" "%INSTALL_DIR%\docs\assets\FXdisk.png" >nul
copy /Y "%~dp0FXdisk_icon.png" "%INSTALL_DIR%\docs\assets\FXdisk_icon.png" >nul
copy /Y "%~dp0fxdisk_main.png" "%INSTALL_DIR%\docs\assets\fxdisk_main.png" >nul
copy /Y "%~dp0README.md" "%INSTALL_DIR%\README.md" >nul
copy /Y "%~dp0LICENSE" "%INSTALL_DIR%\LICENSE" >nul

powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ws = New-Object -ComObject WScript.Shell; " ^
  "$sm = [Environment]::GetFolderPath('CommonPrograms') + '\FXdisk'; " ^
  "if (-not (Test-Path $sm)) { New-Item -ItemType Directory -Path $sm -Force | Out-Null }; " ^
  "$s1 = $ws.CreateShortcut($sm + '\FXdisk.lnk'); $s1.TargetPath = '%INSTALL_DIR%\fxdisk.exe'; $s1.WorkingDirectory = '%INSTALL_DIR%'; $s1.Save(); " ^
  "$s2 = $ws.CreateShortcut($sm + '\FXdisk Help.lnk'); $s2.TargetPath = '%INSTALL_DIR%\docs\help.html'; $s2.Save(); " ^
  "$dt = [Environment]::GetFolderPath('CommonDesktopDirectory'); " ^
  "$s3 = $ws.CreateShortcut($dt + '\FXdisk.lnk'); $s3.TargetPath = '%INSTALL_DIR%\fxdisk.exe'; $s3.WorkingDirectory = '%INSTALL_DIR%'; $s3.Save(); " ^
  "$reg = 'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FXdisk'; " ^
  "New-Item -Path $reg -Force | Out-Null; " ^
  "Set-ItemProperty -Path $reg -Name 'DisplayName' -Value 'FXdisk 1.1.0'; " ^
  "Set-ItemProperty -Path $reg -Name 'DisplayVersion' -Value '1.1.0'; " ^
  "Set-ItemProperty -Path $reg -Name 'Publisher' -Value 'FXdesignz FZC'; " ^
  "Set-ItemProperty -Path $reg -Name 'InstallLocation' -Value '%INSTALL_DIR%'; " ^
  "Set-ItemProperty -Path $reg -Name 'DisplayIcon' -Value '%INSTALL_DIR%\fxdisk.exe'; " ^
  "Set-ItemProperty -Path $reg -Name 'UninstallString' -Value ('cmd.exe /c rmdir /s /q \"' + '%INSTALL_DIR%' + '\" & reg delete \"HKLM\Software\Microsoft\Windows\CurrentVersion\Uninstall\FXdisk\" /f');"

echo FXdisk 1.1.0 installed successfully!
start "" "%INSTALL_DIR%\fxdisk.exe"
