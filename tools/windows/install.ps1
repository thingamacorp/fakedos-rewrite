# Install FakeDOS for the current user. No administrator rights.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1 [-Autostart | -NoAutostart]
#
# -Autostart    start the tray icon at login (off unless you ask for it)
# -NoAutostart  undo that
# Without either, an earlier choice stays as it is.
param(
    [switch]$Autostart,
    [switch]$NoAutostart,
    [string]$Data = (Join-Path $PSScriptRoot 'recovered'),
    [string]$Assets = (Join-Path $PSScriptRoot 'assets')
)
$ErrorActionPreference = 'Stop'
if ($Autostart -and $NoAutostart) { throw 'Choose -Autostart or -NoAutostart.' }

$target = Join-Path $env:LOCALAPPDATA 'Programs\FakeDOS'
$marker = Join-Path $target '.installed-by-fakedos'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'FakeDOS'
$startup = Join-Path ([Environment]::GetFolderPath('Startup')) 'FakeDOS.lnk'
$programs = 'fakedos.exe', 'fakedosw.exe', 'FakeDOS.scr', 'SDL3.dll'

foreach ($name in $programs) {
    if (-not (Test-Path -LiteralPath (Join-Path $PSScriptRoot $name))) { throw "Missing $name next to this script." }
}
if (-not (Test-Path -LiteralPath $Data)) { throw "No recovered data at $Data (see README, -Data)." }
if ((Test-Path -LiteralPath $target) -and -not (Test-Path -LiteralPath $marker) -and
    (Get-ChildItem -LiteralPath $target -Force)) {
    throw "$target exists and was not made by this script."
}

New-Item -ItemType Directory -Force -Path $target, $menu | Out-Null
New-Item -ItemType File -Force -Path $marker | Out-Null
foreach ($name in $programs) {
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot $name) -Destination $target -Force
}
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'uninstall.ps1') -Destination $target -Force
foreach ($pair in @(@($Data, 'recovered'), @($Assets, 'assets'))) {
    $to = Join-Path $target $pair[1]
    if (Test-Path -LiteralPath $pair[0]) {
        if (Test-Path -LiteralPath $to) { Remove-Item -LiteralPath $to -Recurse -Force }
        Copy-Item -LiteralPath $pair[0] -Destination $to -Recurse
    } else {
        Write-Host "Note: nothing at $($pair[0]); sounds and pictures will be missing."
    }
}

$shell = New-Object -ComObject WScript.Shell
function New-Shortcut([string]$Path, [string]$Arguments) {
    $link = $shell.CreateShortcut($Path)
    $link.TargetPath = Join-Path $target 'fakedosw.exe'
    $link.Arguments = $Arguments
    $link.WorkingDirectory = $target
    $link.Save()
}
New-Shortcut (Join-Path $menu 'FakeDOS.lnk') '--fullscreen'
New-Shortcut (Join-Path $menu 'FakeDOS tray icon.lnk') '--tray'
New-Shortcut (Join-Path $menu 'FakeDOS settings.lnk') '--preferences'

if ($Autostart) {
    New-Shortcut $startup '--tray'
    Write-Host 'The tray icon starts at login. Undo: install.ps1 -NoAutostart'
} elseif ($NoAutostart) {
    if (Test-Path -LiteralPath $startup) { Remove-Item -LiteralPath $startup }
    Write-Host 'Start at login is off.'
} elseif (Test-Path -LiteralPath $startup) {
    Write-Host 'Start at login stays on.'
} else {
    Write-Host 'Start at login is off (-Autostart turns it on).'
}
Write-Host "Installed in $target"
