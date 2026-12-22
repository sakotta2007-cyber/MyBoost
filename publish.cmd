@echo off
rem Build MyBoost and publish a GitHub Release for the version in Cargo.toml.
rem Requires: Git, GitHub CLI (gh) and "gh auth login" done once.
rem Usage: bump version in Cargo.toml, then run publish.cmd
setlocal
cd /d "%~dp0"

rem --- version from the first "version = ..." line of Cargo.toml ---
set "VER="
for /f "tokens=2 delims==" %%v in ('findstr /b /c:"version = " Cargo.toml') do if not defined VER set "VER=%%v"
set "VER=%VER: =%"
set VER=%VER:"=%
if not defined VER (
    echo [ERROR] Could not read version from Cargo.toml
    exit /b 1
)
echo Version: %VER%

call build.cmd
if errorlevel 1 exit /b 1

git add -A
if errorlevel 1 exit /b 1
git diff --cached --quiet
if errorlevel 1 (
    git commit -m "Release v%VER%"
    if errorlevel 1 exit /b 1
) else (
    echo No changes to commit.
)
git push origin main
if errorlevel 1 exit /b 1

gh release view "v%VER%" >nul 2>nul
if not errorlevel 1 (
    echo [ERROR] Release v%VER% already exists on GitHub. Bump version in Cargo.toml first.
    exit /b 1
)
gh release create "v%VER%" "MyBoost.exe" --title "MyBoost %VER%" --generate-notes
if errorlevel 1 exit /b 1
echo.
echo Published: v%VER%
endlocal
