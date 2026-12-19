@echo off
rem Installs CM for this user. `install.cmd /remove` takes it away again.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install.ps1" %*
set result=%errorlevel%
rem Keeps the window open after a double click.
echo %cmdcmdline% | find /i "/c" >nul && if not defined CM_NO_PAUSE pause
exit /b %result%
