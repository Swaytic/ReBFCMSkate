@echo off
setlocal
cd /d "%~dp0"
set "CARGO_TARGET_DIR=%~dp0target"
where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust is not installed. Install it from https://rustup.rs and run Build.bat again.
  pause
  exit /b 1
)
echo Building ReBFCM Skate. The first build takes a few minutes.
cargo build --release
if errorlevel 1 (
  echo.
  echo The build failed. See the messages above.
  pause
  exit /b 1
)
copy /y "target\release\bfcm-skate.exe" "ReBFCM Skate.exe" >nul
echo.
echo Done: "%~dp0ReBFCM Skate.exe"
pause
