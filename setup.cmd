@echo off
rem Gets this machine ready to build Botcito. Same as: .\scripts\setup.ps1 [-Check]
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0scripts\setup.ps1" %*
set "rc=%errorlevel%"
rem Keep the window open on failure when double-clicked from Explorer.
if not "%rc%"=="0" echo %cmdcmdline% | find /i "%~f0" >nul && pause
exit /b %rc%
