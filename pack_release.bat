@echo off
setlocal
cd /d "%~dp0"

set "STAGE=%TEMP%\ModX_HTeam_AutoFarmNRB_v108_Stage"
set "ZIP=release\ModX_HTeam_AutoFarmNRB_v108_Public.zip"
if not exist "release" mkdir "release" >nul 2>&1

if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game" >nul 2>&1
mkdir "%STAGE%\build\windows" >nul 2>&1

copy /y ModX_HTeam_AutoFarmNRB.exe "%STAGE%\" >nul
copy /y update.exe "%STAGE%\" >nul
copy /y HDSD.md "%STAGE%\" >nul
if exist HDSD.txt copy /y HDSD.txt "%STAGE%\" >nul
copy /y README.md "%STAGE%\" >nul
if exist build\appicon.ico copy /y build\appicon.ico "%STAGE%\build\" >nul
if exist build\windows\icon.ico copy /y build\windows\icon.ico "%STAGE%\build\windows\" >nul
copy /y game\NroClient250.exe "%STAGE%\game\" >nul
copy /y game\nro-swarm.exe "%STAGE%\game\" >nul
if exist game\assets robocopy game\assets "%STAGE%\game\assets" /E /NFL /NDL /NJH /NJS /NC /NS >nul

if exist "%STAGE%\data" rmdir /s /q "%STAGE%\data"
if exist "%STAGE%\logs" rmdir /s /q "%STAGE%\logs"
if exist "%STAGE%\game\rms_cache" rmdir /s /q "%STAGE%\game\rms_cache"
del /f /q "%STAGE%\game\*.log" 2>nul
del /f /q "%STAGE%\game\*.pdb" 2>nul

powershell -NoProfile -Command "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory('%STAGE%', (Join-Path (Resolve-Path '.').Path '%ZIP%'), [System.IO.Compression.CompressionLevel]::Optimal, $false)"
if errorlevel 1 exit /b 1
rmdir /s /q "%STAGE%" 2>nul

echo PACKED: %ZIP%
