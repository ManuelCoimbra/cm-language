# Copies CM to a folder of this user and puts it in PATH. Needs no administrator.
param([string]$Action = "")
$ErrorActionPreference = "Stop"
$target = if ($env:CM_HOME) { $env:CM_HOME } else { Join-Path $env:LOCALAPPDATA "Programs\CM" }
$marker = Join-Path $target "cm.exe"

function Set-UserPath([bool]$Add) {
    # Read without expanding, so that `%...%` in other entries stays as it is.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey("Environment", $true)
    $old = [string]$key.GetValue("Path", "", "DoNotExpandEnvironmentNames")
    $parts = @($old -split ";" | Where-Object { $_ -and $_.TrimEnd("\") -ne $target })
    if ($Add) { $parts += $target }
    $key.SetValue("Path", ($parts -join ";"), "ExpandString")
    $key.Close()
    # Setting any variable this way tells the running programs that the environment changed.
    [Environment]::SetEnvironmentVariable("CM_INSTALLED", $null, "User")
}

if ((Test-Path $target) -and -not (Test-Path $marker) -and (Get-ChildItem $target -Force | Select-Object -First 1)) {
    Write-Host "The folder $target exists and is not CM's. Nothing was changed."
    exit 1
}
if ($Action -eq "/remove") {
    if (Test-Path $target) { Remove-Item -Recurse -Force $target }
    Set-UserPath $false
    Write-Host "CM is removed."
    exit 0
}
if ($Action) { Write-Host "Unknown option $Action (there is only /remove)"; exit 2 }

$source = Split-Path -Parent $MyInvocation.MyCommand.Path
if ((Resolve-Path $source).Path.TrimEnd("\") -eq $target.TrimEnd("\")) {
    Write-Host "Run the installer from the unpacked package, not from $target."
    exit 1
}
Write-Host "Installing CM in $target ..."
if (Test-Path $target) { Remove-Item -Recurse -Force $target }
New-Item -ItemType Directory -Force $target | Out-Null
Copy-Item -Recurse -Force (Join-Path $source "*") $target
Set-UserPath $true
& $marker doctor
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
Write-Host ""
Write-Host "Open a new terminal and try: cm doctor"
Write-Host "The guide is $target\docs\GUIDE.md"
