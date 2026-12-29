$ErrorActionPreference = 'Stop'

$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
if (!(Test-Path -LiteralPath $vswhere -PathType Leaf)) {
    throw "Visual Studio Installer's vswhere.exe was not found at $vswhere."
}
$options = '-latest', '-products', '*', '-version', '[17.0,18.0)',
    '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-property', 'installationPath'
$installation = & $vswhere @options
if ($LASTEXITCODE -ne 0 -or !$installation) {
    throw 'Visual Studio 2022 with the MSVC x86 build tools is required.'
}
$root = if ($env:FPARKAN_GOG_ROOT) { $env:FPARKAN_GOG_ROOT } else { 'C:\GOG Games\Parkan - Iron Strategy' }
$dll = Join-Path $root 'iron3d.dll'
$expected = 'd1dc4ea8535e2069b0a05c9e8be2724dd438ba44cca7a83007d8b2e50f9e35fa'
if ((Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expected) {
    throw "Unexpected iron3d.dll SHA-256 at $dll."
}
$vcvars = Join-Path $installation 'VC/Auxiliary/Build/vcvars32.bat'
$output = Join-Path $PSScriptRoot '../../target/oracle/iron3d-clock'
New-Item -ItemType Directory -Path $output -Force | Out-Null
Push-Location -LiteralPath $output
try {
    $source = Join-Path $PSScriptRoot 'iron3d_clock.cpp'
    $build = 'call "{0}" && cl.exe /nologo /O2 /W4 /WX /MT /EHsc "{1}" /link /SUBSYSTEM:CONSOLE /OUT:iron3d-clock.exe' -f $vcvars, $source
    & $env:ComSpec /d /c $build
    if ($LASTEXITCODE -ne 0) {
        throw "Building iron3d-clock.exe failed with exit code $LASTEXITCODE."
    }
} finally {
    Pop-Location
}
