<#
.SYNOPSIS
  Instala hwdash-agent y todas sus dependencias en Windows, sin intervención.

.DESCRIPTION
  Idempotente: se puede repetir para actualizar. Pasos:
    1. Driver PawnIO (necesario para temperatura/potencia de CPU). Versión fijada
       y verificada por SHA256. Usa PawnIO_setup.exe si está junto al script
       (instalación sin Internet); si no, lo descarga de GitHub.
    2. Copia hwdash-agent.exe y hwdash-sensors.exe a "C:\Program Files\hwdash".
       hwdash-sensors es autocontenido: no requiere .NET instalado.
    3. Token: usa -Token, o reutiliza el de una instalación previa, o genera uno.
       Se guarda en C:\ProgramData\hwdash\agent.token (sólo SYSTEM y Administradores).
    4. Servicio "hwdash-agent" (LocalSystem, inicio automático, sin iniciar sesión,
       reinicio automático si falla).
    5. Regla de firewall: puerto TCP sólo para la subred local (perfiles Privado y Dominio).
    6. Verificación: pide una muestra al servicio e informa qué métricas llegan.

  Uso (PowerShell como administrador, o doble clic en install.cmd):
    .\install-agent.ps1
    .\install-agent.ps1 -Token "mi-token" -Port 9123
  Log: C:\ProgramData\hwdash\install.log

.PARAMETER Port
  Puerto de escucha del agente (por defecto 9123).
.PARAMETER Token
  Token compartido con la Orange Pi. Si se omite se reutiliza o se genera.
.PARAMETER SkipPawnIO
  No instalar el driver (la temperatura/potencia de CPU quedarán en «—»).
.PARAMETER NoFirewall
  No crear la regla de firewall.
#>
[CmdletBinding()]
param(
  [int]$Port = 9123,
  [string]$Token = "",
  [switch]$SkipPawnIO,
  [switch]$NoFirewall,
  [string]$InstallDir = (Join-Path $env:ProgramFiles "hwdash")
)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"
# Salida en UTF-8 (legible por SSH y en el log).
try { [Console]::OutputEncoding = [Text.Encoding]::UTF8 } catch { }

# --- Versión fijada de PawnIO (https://github.com/namazso/PawnIO.Setup) -------
$PawnIOVersion = [version]"2.2.0"
$PawnIOUrl = "https://github.com/namazso/PawnIO.Setup/releases/download/2.2.0/PawnIO_setup.exe"
$PawnIOSha256 = "1F519A22E47187F70A1379A48CA604981C4FCF694F4E65B734AAA74A9FBA3032"

$ServiceName = "hwdash-agent"
$DataDir = Join-Path $env:ProgramData "hwdash"
$TokenFile = Join-Path $DataDir "agent.token"
$AgentExe = Join-Path $InstallDir "hwdash-agent.exe"
$SensorsExe = Join-Path $InstallDir "hwdash-sensors.exe"

function Step($msg) { Write-Host ""; Write-Host "==> $msg" -ForegroundColor Cyan }

function Assert-Admin {
  $p = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
  if (-not $p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "Ejecuta como administrador (o usa install.cmd, que lo solicita)."
  }
  if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") {
    throw "Sólo x64 por ahora (arquitectura: $env:PROCESSOR_ARCHITECTURE)."
  }
}

# LibreHardwareMonitorLib detecta PawnIO por esta misma clave del registro.
function Get-PawnIOVersion {
  foreach ($k in @(
      "HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO",
      "HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\PawnIO")) {
    $v = (Get-ItemProperty -Path $k -ErrorAction SilentlyContinue).DisplayVersion
    if ($v) { try { return [version]$v } catch { return [version]"0.0" } }
  }
  return $null
}

# Devuelve $true si hace falta reiniciar.
function Install-PawnIO {
  $current = Get-PawnIOVersion
  if ($current -and $current -ge $PawnIOVersion) {
    Write-Host "PawnIO $current ya está instalado."
    return $false
  }
  $setup = Join-Path $PSScriptRoot "PawnIO_setup.exe"
  if (Test-Path $setup) {
    Write-Host "Usando $setup (instalación sin descarga)."
  } else {
    $setup = Join-Path $env:TEMP "PawnIO_setup_$PawnIOVersion.exe"
    Write-Host "Descargando PawnIO $PawnIOVersion..."
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -Uri $PawnIOUrl -OutFile $setup -UseBasicParsing
  }
  $hash = (Get-FileHash -Path $setup -Algorithm SHA256).Hash
  if ($hash -ne $PawnIOSha256) {
    throw "El SHA256 de PawnIO_setup.exe no coincide (esperado $PawnIOSha256, obtenido $hash). No se instala."
  }
  $sig = Get-AuthenticodeSignature -FilePath $setup
  Write-Host "Firma del instalador: $($sig.Status) $($sig.SignerCertificate.Subject)"

  Write-Host "Instalando PawnIO $PawnIOVersion (silencioso)..."
  $p = Start-Process -FilePath $setup -ArgumentList "-install", "-silent" -Wait -PassThru
  switch ($p.ExitCode) {
    0 { Write-Host "PawnIO instalado." ; $reboot = $false }
    3010 { Write-Warning "PawnIO instalado; Windows pide reiniciar para activarlo."; $reboot = $true }
    default { throw "El instalador de PawnIO terminó con código $($p.ExitCode)." }
  }
  $after = Get-PawnIOVersion
  if (-not $after) { Write-Warning "PawnIO no aparece en el registro tras instalarlo." }
  else { Write-Host "PawnIO detectado: $after" }
  return $reboot
}

function Get-OrCreateToken {
  if ($Token) { return $Token }
  if (Test-Path $TokenFile) {
    $t = (Get-Content -Raw -Path $TokenFile).Trim()
    if ($t) { Write-Host "Reutilizando el token existente."; return $t }
  }
  $bytes = New-Object byte[] 24
  [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($bytes)
  Write-Host "Token generado."
  return ([BitConverter]::ToString($bytes) -replace "-", "").ToLowerInvariant()
}

function Save-Token($value) {
  Set-Content -Path $TokenFile -Value $value -NoNewline -Encoding ASCII
}

# La carpeta guarda el token y logs que lo mencionan: sólo SYSTEM y Administradores.
function Protect-DataDir {
  # Sólo la carpeta: (OI)(CI) no se aplica a ficheros, y con /T dejaba los
  # ficheros existentes sin ninguna entrada (ni los administradores podían
  # escribir install.log). Los ficheros heredan de la carpeta con /reset.
  & icacls $DataDir /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F" /Q | Out-Null
  if (Get-ChildItem -Force $DataDir) {
    & icacls (Join-Path $DataDir "*") /reset /T /Q | Out-Null
  }
}

function Remove-ExistingService {
  $svc = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
  if ($svc) {
    if ($svc.Status -ne "Stopped") {
      Stop-Service -Name $ServiceName -Force
      (Get-Service $ServiceName).WaitForStatus("Stopped", [TimeSpan]::FromSeconds(15))
    }
    & sc.exe delete $ServiceName | Out-Null
    Start-Sleep -Seconds 1
  }
  # Un helper huérfano bloquearía la copia del .exe.
  Get-Process -Name "hwdash-sensors", "hwdash-agent" -ErrorAction SilentlyContinue | Stop-Process -Force
}

# ---------------------------------------------------------------------------
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
Protect-DataDir
Start-Transcript -Path (Join-Path $DataDir "install.log") -Append | Out-Null
try {
  Assert-Admin
  foreach ($f in "hwdash-agent.exe", "hwdash-sensors.exe") {
    if (-not (Test-Path (Join-Path $PSScriptRoot $f))) { throw "Falta $f junto al script." }
  }

  $needsReboot = $false
  if ($SkipPawnIO) {
    Step "PawnIO: omitido (-SkipPawnIO)"
  } else {
    Step "Driver PawnIO"
    $needsReboot = Install-PawnIO
  }

  Step "Binarios en $InstallDir"
  Remove-ExistingService
  New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
  # Copia de la versión anterior: si la nueva no responde, se restaura.
  $hadPrev = Test-Path $AgentExe
  if ($hadPrev) {
    Copy-Item -Force $AgentExe "$AgentExe.prev"
    if (Test-Path $SensorsExe) { Copy-Item -Force $SensorsExe "$SensorsExe.prev" }
  }
  Copy-Item -Force (Join-Path $PSScriptRoot "hwdash-agent.exe") $AgentExe
  Copy-Item -Force (Join-Path $PSScriptRoot "hwdash-sensors.exe") $SensorsExe

  Step "Token"
  $tokenValue = Get-OrCreateToken
  Save-Token $tokenValue

  Step "Servicio $ServiceName"
  $bin = "`"$AgentExe`" --service --listen 0.0.0.0:$Port --token-file `"$TokenFile`""
  New-Service -Name $ServiceName -BinaryPathName $bin -DisplayName "hwdash agent" `
    -Description "Métricas de CPU/GPU/RAM para el dashboard hwdash (GET /v1/sample)." `
    -StartupType Automatic | Out-Null
  # Reinicio automático: 5 s, 10 s y luego 30 s; el contador se reinicia a diario.
  & sc.exe failure $ServiceName reset= 86400 actions= restart/5000/restart/10000/restart/30000 | Out-Null
  & sc.exe failureflag $ServiceName 1 | Out-Null

  if ($NoFirewall) {
    Step "Firewall: omitido (-NoFirewall)"
  } else {
    Step "Firewall (TCP $Port, sólo subred local)"
    Get-NetFirewallRule -DisplayName "hwdash-agent" -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    New-NetFirewallRule -DisplayName "hwdash-agent" -Direction Inbound -Action Allow -Protocol TCP `
      -LocalPort $Port -RemoteAddress LocalSubnet -Profile Private, Domain -Program $AgentExe | Out-Null
  }

  Step "Arranque y verificación"
  Start-Service -Name $ServiceName
  $sample = $null
  # La primera lectura de sensores puede tardar unos segundos.
  for ($i = 0; $i -lt 20 -and -not $sample; $i++) {
    Start-Sleep -Seconds 1
    try {
      $sample = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/v1/sample" -TimeoutSec 3 `
        -Headers @{ Authorization = "Bearer $tokenValue" }
      if ($null -eq $sample.cpu.temp_c -and $i -lt 15) { $sample = $null }  # esperar al helper
    } catch { }
  }
  if (-not $sample) {
    try {
      $sample = Invoke-RestMethod -Uri "http://127.0.0.1:$Port/v1/sample" -TimeoutSec 3 `
        -Headers @{ Authorization = "Bearer $tokenValue" }
    } catch { Write-Warning "El servicio no respondió: $_. Log: $DataDir\agent.log" }
  }
  if (-not $sample -and $hadPrev) {
    Step "La versión nueva no responde: restaurando la anterior"
    Stop-Service -Name $ServiceName -Force -ErrorAction SilentlyContinue
    Get-Process -Name "hwdash-sensors", "hwdash-agent" -ErrorAction SilentlyContinue | Stop-Process -Force
    Copy-Item -Force "$AgentExe.prev" $AgentExe
    if (Test-Path "$SensorsExe.prev") { Copy-Item -Force "$SensorsExe.prev" $SensorsExe }
    Start-Service -Name $ServiceName
    throw "Instalación fallida: se restauró la versión anterior. Log: $DataDir\agent.log"
  }
  if (-not $sample) { throw "El agente no responde. Log: $DataDir\agent.log" }
  if ($sample) {
    function Show($label, $v, $unit) { if ($null -eq $v) { "{0,-18} —" -f $label } else { "{0,-18} {1:N1} {2}" -f $label, $v, $unit } }
    $gpu = $sample.gpus | Select-Object -First 1
    Write-Host ("Equipo:            {0} ({1})" -f $sample.host.name, $sample.host.os_version)
    Write-Host ("CPU:               {0}" -f $sample.cpu.name)
    Write-Host (Show "  uso" $sample.cpu.usage_pct "%")
    Write-Host (Show "  temperatura" $sample.cpu.temp_c "°C")
    Write-Host (Show "  potencia" $sample.cpu.power_w "W")
    Write-Host ("GPU:               {0}" -f $(if ($gpu) { $gpu.name } else { "—" }))
    if ($gpu) {
      Write-Host (Show "  uso" $gpu.usage_pct "%")
      Write-Host (Show "  temperatura" $gpu.temp_c "°C")
      Write-Host (Show "  potencia" $gpu.power_w "W")
    }
    if ($null -eq $sample.cpu.temp_c) {
      if ($needsReboot) { Write-Warning "Reinicia Windows para activar PawnIO; después aparecerá la temperatura de CPU." }
      else { Write-Warning "Sin temperatura de CPU. Revisa $DataDir\agent.log." }
    }
  }

  $ips = Get-NetIPAddress -AddressFamily IPv4 |
    Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" } |
    Select-Object -ExpandProperty IPAddress
  $public = Get-NetConnectionProfile | Where-Object NetworkCategory -eq "Public"
  if ($public -and -not $NoFirewall) {
    Write-Warning "Red '$($public.InterfaceAlias)' es Pública: la regla de firewall no aplica. Cámbiala a Privada."
  }

  Step "Listo. Configura la Orange Pi con:"
  Write-Host "  /etc/hwdash/server.toml  ->  [source] url = `"http://$($ips | Select-Object -First 1):$Port`""
  # El token no se imprime: la salida puede acabar en logs (update-agents.sh).
  Write-Host "  /etc/hwdash/server.env   ->  HWDASH_SOURCE_TOKEN=<token>   (type `"$TokenFile`" como administrador)"
  if ($ips.Count -gt 1) { Write-Host "  (IPs de este equipo: $($ips -join ', '))" }
} finally {
  Stop-Transcript | Out-Null
}
