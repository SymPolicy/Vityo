param(
  [string]$Source = $PSScriptRoot,
  [string]$Destination = "$env:LOCALAPPDATA\Programs\Vityo-Nightly"
)
$ErrorActionPreference = "Stop"
$resolvedSource = (Resolve-Path -LiteralPath $Source).Path
$app = Join-Path $resolvedSource "vityo.exe"
$agent = Join-Path $resolvedSource "components\vityo-coding-agent.exe"
if (-not (Test-Path -LiteralPath $app -PathType Leaf)) { throw "Vityo application executable is missing" }
if (-not (Test-Path -LiteralPath $agent -PathType Leaf)) { throw "Packaged vityo-coding-agent component is missing" }

$destinationParent = Split-Path -Parent $Destination
New-Item -ItemType Directory -Force -Path $destinationParent | Out-Null
$staging = Join-Path $destinationParent "Vityo-Nightly.installing"
$backup = Join-Path $destinationParent "Vityo-Nightly.rollback"
if ((Test-Path -LiteralPath $staging) -or (Test-Path -LiteralPath $backup)) {
  throw "A previous Vityo install transaction requires recovery"
}
$previousMoved = $false
$candidateActivated = $false
try {
  New-Item -ItemType Directory -Path $staging | Out-Null
  Copy-Item -Path "$resolvedSource\*" -Destination $staging -Recurse
  if (Test-Path -LiteralPath $Destination) {
    Move-Item -LiteralPath $Destination -Destination $backup
    $previousMoved = $true
  }
  Move-Item -LiteralPath $staging -Destination $Destination
  $candidateActivated = $true
  $shell = New-Object -ComObject WScript.Shell
  $shortcut = $shell.CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Vityo Nightly.lnk")
  $shortcut.TargetPath = Join-Path $Destination "vityo.exe"
  $shortcut.WorkingDirectory = $Destination
  $shortcut.Save()
  if (Test-Path -LiteralPath $backup) { Remove-Item -LiteralPath $backup -Recurse -Force }
} catch {
  if ($candidateActivated -and (Test-Path -LiteralPath $Destination)) {
    Remove-Item -LiteralPath $Destination -Recurse -Force
  }
  if ($previousMoved -and (Test-Path -LiteralPath $backup)) {
    Move-Item -LiteralPath $backup -Destination $Destination
  }
  if (Test-Path -LiteralPath $staging) { Remove-Item -LiteralPath $staging -Recurse -Force }
  throw
}
Write-Output $Destination
