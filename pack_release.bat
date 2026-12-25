@echo off
setlocal
cd /d "%~dp0"

set "STAGE=%TEMP%\ModX_HTeam_AutoFarmNRB_v106_Stage"
set "ZIP=release\ModX_HTeam_AutoFarmNRB_v106_Public.zip"
if not exist "release" mkdir "release" >nul 2>&1

if exist "%STAGE%" rmdir /s /q "%STAGE%"
if exist "%ZIP%" del /f /q "%ZIP%"
mkdir "%STAGE%\game" >nul 2>&1
mkdir "%STAGE%\build" >nul 2>&1

copy /y ModX_HTeam_AutoFarmNRB.exe "%STAGE%\" >nul
copy /y HDSD.md "%STAGE%\" >nul
copy /y README.md "%STAGE%\" >nul
if exist build\appicon.ico copy /y build\appicon.ico "%STAGE%\build\" >nul
copy /y game\NroClient250.exe "%STAGE%\game\" >nul
copy /y game\nro-swarm.exe "%STAGE%\game\" >nul
if exist game\assets robocopy game\assets "%STAGE%\game\assets" /E /NFL /NDL /NJH /NJS /NC /NS >nul

if exist "%STAGE%\data" rmdir /s /q "%STAGE%\data"
del /f /q "%STAGE%\game\*.log" 2>nul
del /f /q "%STAGE%\game\*.pdb" 2>nul

powershell -NoProfile -Command "Add-Type -AssemblyName System.IO.Compression.FileSystem; [System.IO.Compression.ZipFile]::CreateFromDirectory('%STAGE%', (Join-Path (Resolve-Path '.').Path '%ZIP%'), [System.IO.Compression.CompressionLevel]::Optimal, $false)"
if errorlevel 1 exit /b 1
rmdir /s /q "%STAGE%" 2>nul

echo PACKED: %ZIP%
