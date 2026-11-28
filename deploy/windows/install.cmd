@echo off
rem Instalador de hwdash-agent: doble clic, o desde una consola:
rem   install.cmd -Token "mi-token" -Port 9123
rem Pide permisos de administrador si hace falta.
setlocal
net session >nul 2>&1
if errorlevel 1 (
  powershell -NoProfile -Command "Start-Process -Verb RunAs -FilePath '%~f0' -ArgumentList '%*'"
  exit /b
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-agent.ps1" %*
set RC=%ERRORLEVEL%
rem Si se abrió con doble clic, dejar la ventana visible para leer el resultado.
echo %CMDCMDLINE% | find /i "%~nx0" >nul && pause
exit /b %RC%
