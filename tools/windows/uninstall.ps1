# Remove what install.ps1 made. Settings are kept unless -Purge is given.
param([switch]$Purge)
$ErrorActionPreference = 'Stop'

$target = Join-Path $env:LOCALAPPDATA 'Programs\FakeDOS'
$menu = Join-Path ([Environment]::GetFolderPath('Programs')) 'FakeDOS'
$startup = Join-Path ([Environment]::GetFolderPath('Startup')) 'FakeDOS.lnk'
$config = Join-Path $env:APPDATA 'FakeDOS'

# Login start goes first, whatever else happens.
if (Test-Path -LiteralPath $startup) { Remove-Item -LiteralPath $startup }
if (Test-Path -LiteralPath $menu) { Remove-Item -LiteralPath $menu -Recurse }

# A running copy holds its files open: stop the ones started from the install.
Get-Process fakedos, fakedosw -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -and $_.Path.StartsWith($target + '\') } |
    Stop-Process -Force -PassThru | Wait-Process

if (Test-Path -LiteralPath (Join-Path $target '.installed-by-fakedos')) {
    Set-Location $env:TEMP
    Remove-Item -LiteralPath $target -Recurse -Force
} elseif (Test-Path -LiteralPath $target) {
    Write-Host "$target was not made by install.ps1; leaving it alone."
}
if ($Purge) {
    foreach ($name in 'fdos.cfg', 'app.cfg', 'tray.lock') {
        $file = Join-Path $config $name
        if (Test-Path -LiteralPath $file) { Remove-Item -LiteralPath $file }
    }
    if ((Test-Path -LiteralPath $config) -and -not (Get-ChildItem -LiteralPath $config -Force)) {
        Remove-Item -LiteralPath $config
    }
    Write-Host 'Removed FakeDOS and its settings.'
} else {
    Write-Host "Removed FakeDOS. Settings are still in $config"
}
