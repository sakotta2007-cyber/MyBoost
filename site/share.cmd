@echo off
rem Starts the local MyBoost site server (if it is not running yet) and opens a
rem public Tuna tunnel. Keep this window open while sharing the link.
rem Requirements: Tuna CLI at C:\Programki\tuna\tuna.exe, logged in once via "tuna login".
setlocal
cd /d "%~dp0"
set "TUNA=C:\Programki\tuna\tuna.exe"
if not exist "%TUNA%" (
    echo [ERROR] Tuna CLI not found: %TUNA%
    echo Download: https://releases.tuna.am/tuna/latest/tuna_windows_amd64.zip
    exit /b 1
)

rem Start the static site server on port 8080 in the background if it is not listening yet.
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "if (-not (Get-NetTCPConnection -LocalPort 8080 -State Listen -ErrorAction SilentlyContinue)) { Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-File','%~dp0serve.ps1','-Port','8080','-NoBrowser' }"

echo Starting public tunnel. Look for the https://...a.2na.am link below.
echo The first visit in a browser asks to press "Посетить" once. Keep this window open.
echo Press Ctrl+C to stop sharing.
echo.
"%TUNA%" http 8080 --log=stdout --inspect=false
if errorlevel 1 pause
endlocal
