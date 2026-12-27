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
$vcvars = Join-Path $installation 'VC/Auxiliary/Build/vcvars32.bat'
$output = Join-Path $PSScriptRoot '../../target/oracle'
New-Item -ItemType Directory -Path $output -Force | Out-Null
Push-Location -LiteralPath $output
try {
    $build = 'call "{0}" && cl.exe /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT ..\..\tools\oracle\world3d_manual_query.cpp /link /INCREMENTAL:NO' -f $vcvars
    & $env:ComSpec /d /c $build
    if ($LASTEXITCODE -ne 0) {
        throw "Building the World3D manual query oracle failed with exit code $LASTEXITCODE."
    }
} finally {
    Pop-Location
}
