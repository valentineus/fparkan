$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$installation = & $vswhere -latest -products '*' -version '[17.0,18.0)' `
    -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if ($LASTEXITCODE -ne 0 -or !$installation) { throw 'Visual Studio 2022 x86 tools were not found.' }
$vcvars = Join-Path $installation 'VC/Auxiliary/Build/vcvars32.bat'
$source = Join-Path $PSScriptRoot 'control_physical_distribution.cpp'
$output = Join-Path $PSScriptRoot '../../target/oracle'
New-Item -ItemType Directory -Path $output -Force | Out-Null
Push-Location -LiteralPath $output
try {
    $build = 'call "{0}" && cl.exe /nologo /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32 "{1}" /Fe:control-physical-distribution.exe' -f $vcvars, $source
    & $env:ComSpec /d /c $build
    if ($LASTEXITCODE -ne 0) { throw "Building control-physical-distribution.exe failed with exit code $LASTEXITCODE." }
} finally {
    Pop-Location
}
