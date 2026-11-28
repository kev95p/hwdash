<#
.SYNOPSIS
  Desinstala hwdash-agent. Ejecutar como administrador.
.PARAMETER Purge
  Borra también C:\ProgramData\hwdash (token y logs).
.NOTES
  El driver PawnIO no se elimina porque otras herramientas (LibreHardwareMonitor,
  FanControl...) pueden usarlo. Quítalo desde Configuración > Aplicaciones > PawnIO.
#>
[CmdletBinding()]
param([switch]$Purge)
$ErrorActionPreference = "Continue"
$Name = "hwdash-agent"
if (Get-Service -Name $Name -ErrorAction SilentlyContinue) {
  Stop-Service -Name $Name -Force
  & sc.exe delete $Name | Out-Null
}
Get-Process -Name "hwdash-sensors", "hwdash-agent" -ErrorAction SilentlyContinue | Stop-Process -Force
Get-NetFirewallRule -DisplayName "hwdash-agent" -ErrorAction SilentlyContinue | Remove-NetFirewallRule
Remove-Item -Recurse -Force (Join-Path $env:ProgramFiles "hwdash") -ErrorAction SilentlyContinue
if ($Purge) { Remove-Item -Recurse -Force (Join-Path $env:ProgramData "hwdash") -ErrorAction SilentlyContinue }
Write-Host "hwdash-agent desinstalado. PawnIO sigue instalado (ver Configuración > Aplicaciones)."
