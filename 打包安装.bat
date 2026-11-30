@echo off
rem Build and install TD Launcher. Steps are in app\scripts\build-install.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0app\scripts\build-install.ps1"
if errorlevel 1 (
  echo.
  echo Build failed. Send the error above to Claude.
  pause
  exit /b 1
)
timeout /t 5 >nul
