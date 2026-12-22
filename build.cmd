@echo off
rem Build MyBoost (release) and update MyBoost.exe in the project root.
rem Uses the Rust toolchain installed in C:\Programki\Rust (GNU toolchain).
setlocal
set "RUSTUP_HOME=C:\Programki\Rust\rustup"
set "CARGO_HOME=C:\Programki\Rust\cargo"
set "TC=C:\Programki\Rust\rustup\toolchains\stable-x86_64-pc-windows-gnu\lib\rustlib\x86_64-pc-windows-gnu\bin"
set "PATH=C:\Programki\Rust\cargo\bin;%TC%\self-contained;%TC%;%PATH%"
cd /d "%~dp0"
cargo build --release
if errorlevel 1 (
    echo.
    echo [ERROR] Build failed.
    exit /b 1
)
copy /y "target\release\myboost.exe" "MyBoost.exe" >nul
echo.
echo Done: %~dp0MyBoost.exe
endlocal
