@echo off
rem Local preview server for the MyBoost website (default http://localhost:8080/).
rem Usage: serve.cmd [-Port 8090] [-NoBrowser]
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0serve.ps1" %*
