@echo off
setlocal

cd /d "%~dp0" || exit /b 1

where cargo >nul 2>nul
if errorlevel 1 (
    echo ERROR: Cargo was not found. Install Rust and ensure Cargo is on PATH.
    exit /b 1
)

echo Building zvelt amongus (injector + DLL) in release mode...
cargo build --release
if errorlevel 1 (
    echo ERROR: Cargo build failed.
    exit /b 1
)

if not exist "build" mkdir "build"
if errorlevel 1 (
    echo ERROR: Could not create the build directory.
    exit /b 1
)

copy /Y "target\release\among_us_injector.exe" "build\among_us_injector.exe" >nul
if errorlevel 1 (
    echo ERROR: Could not copy the injector to build.
    exit /b 1
)

copy /Y "target\release\among_us.dll" "build\among_us.dll" >nul
if errorlevel 1 (
    echo ERROR: Could not copy the DLL to build.
    exit /b 1
)

echo Build complete:
echo   %~dp0build\among_us_injector.exe
echo   %~dp0build\among_us.dll
endlocal
