@echo off
setlocal
cd /d "%~dp0"
set "PATH=%USERPROFILE%\sdk\go1.20.14\bin;C:\Tools\mingw64\bin;%USERPROFILE%\.cargo\bin;%USERPROFILE%\go\bin;%PATH%"

echo [1/6] Build .NET 10 Win32 Client (game\NroClient250.exe)...
pushd client
dotnet publish src\NroClientBase.csproj -c Release -r win-x64 --self-contained true ^
  -p:PublishAot=false -p:PublishSingleFile=true -p:PublishTrimmed=true ^
  -p:IncludeNativeLibrariesForSelfExtract=true -p:EnableCompressionInSingleFile=true ^
  -p:DebugType=none -p:DebugSymbols=false "-p:PathMap=%CD%=/src" -o dist -v minimal
if errorlevel 1 (popd & exit /b 1)
if not exist "..\game" mkdir "..\game" >nul 2>&1
copy /y dist\NroClient250.exe ..\game\NroClient250.exe >nul
popd

echo [2/6] Test + Build Rust IOCP Multi-Session Engine (game\nro-swarm.exe - Win2012+ msvcrt)...
pushd swarm-rs
set "RUSTFLAGS=-C link-self-contained=yes --remap-path-prefix=%USERPROFILE%=/u --remap-path-prefix=%CD%=/src"
cargo +1.77.2-x86_64-pc-windows-gnu test
if errorlevel 1 (popd & exit /b 1)
cargo +1.77.2-x86_64-pc-windows-gnu build --release
if errorlevel 1 (popd & exit /b 1)
copy /y target\release\nro-swarm.exe ..\game\nro-swarm.exe >nul
popd

echo [3/6] Test + Build Pure Rust Win32 Auto-Updater (update.exe - Win2012+ msvcrt)...
pushd updater-rs
set "RUSTFLAGS=-C link-self-contained=yes --remap-path-prefix=%USERPROFILE%=/u --remap-path-prefix=%CD%=/src"
cargo +1.77.2-x86_64-pc-windows-gnu test
if errorlevel 1 (popd & exit /b 1)
cargo +1.77.2-x86_64-pc-windows-gnu build --release
if errorlevel 1 (popd & exit /b 1)
copy /y target\release\update.exe ..\update.exe >nul
popd

echo [4/6] Compile Win32 Resource (winres)...
where go-winres >nul 2>&1
if %errorlevel%==0 (
  go-winres make --in winres\winres.json --arch amd64
  if errorlevel 1 exit /b 1
)

echo [5/6] Test + Build Go QLTK Win7/2012+ (ModX_HTeam_AutoFarmNRB.exe)...
set CGO_ENABLED=0
go test -count=1 ./...
if errorlevel 1 exit /b 1
go build -trimpath -ldflags="-H windowsgui -s -w" -o ModX_HTeam_AutoFarmNRB.exe .
if errorlevel 1 exit /b 1

echo [6/6] Verify Selftests + Win2012R2 PE ABI...
game\NroClient250.exe --selftest
if %errorlevel% neq 0 exit /b 1
update.exe --selftest
if %errorlevel% neq 0 exit /b 1
objdump -p ModX_HTeam_AutoFarmNRB.exe | findstr /i "api-ms-win-core-synch-l1-2-0 bcryptprimitives.dll VCRUNTIME140" >nul && (echo FAIL: Win2012R2 incompatible Go PE & exit /b 1)
objdump -p game\nro-swarm.exe | findstr /i "api-ms-win-core-synch-l1-2-0 bcryptprimitives.dll VCRUNTIME140" >nul && (echo FAIL: Win2012R2 incompatible Rust Swarm PE & exit /b 1)
objdump -p update.exe | findstr /i "api-ms-win-core-synch-l1-2-0 bcryptprimitives.dll VCRUNTIME140" >nul && (echo FAIL: Win2012R2 incompatible Updater PE & exit /b 1)

echo BUILD ALL OK!
