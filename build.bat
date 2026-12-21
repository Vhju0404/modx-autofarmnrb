@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\sdk\go1.20.14\bin;C:\Tools\mingw64\bin;%USERPROFILE%\.cargo\bin;%USERPROFILE%\go\bin;%PATH%"

echo [1/4] Build .NET 10 Win32 Client (game\NroClient250.exe)...
pushd client
dotnet publish src\NroClientBase.csproj -c Release -r win-x64 --self-contained true ^
  -p:PublishAot=false -p:PublishSingleFile=true -p:PublishTrimmed=true ^
  -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true ^
  -p:DebugType=none -p:DebugSymbols=false "-p:PathMap=%CD%=/src" -o dist -v minimal
if errorlevel 1 (popd & exit /b 1)
if not exist "..\game" mkdir "..\game" >nul 2>&1
copy /y dist\NroClient250.exe ..\game\NroClient250.exe >nul
popd

echo [2/4] Build Rust IOCP Multi-Session Engine (game\nro-swarm.exe - Win2012+ msvcrt)...
pushd swarm-rs
set "RUSTFLAGS=-C link-self-contained=yes --remap-path-prefix=%USERPROFILE%=/u --remap-path-prefix=%CD%=/src"
cargo +1.77.2-x86_64-pc-windows-gnu build --release
if errorlevel 1 (popd & exit /b 1)
copy /y target\release\nro-swarm.exe ..\game\nro-swarm.exe >nul
popd

echo [3/4] Compile Win32 Resource (winres)...
where go-winres >nul 2>&1
if %errorlevel%==0 (
  go-winres make --in winres\winres.json --arch amd64
  if errorlevel 1 exit /b 1
)

echo [4/4] Build Go QLTK Win7/2012+ (ModX_HTeam_AutoFarmNRB.exe)...
set CGO_ENABLED=0
go build -trimpath -ldflags="-H windowsgui -s -w" -o ModX_HTeam_AutoFarmNRB.exe .
if errorlevel 1 exit /b 1

echo BUILD ALL OK!
