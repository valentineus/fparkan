$ErrorActionPreference = 'Stop'
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio/Installer/vswhere.exe'
$install = & $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
$vcvars = Join-Path $install 'VC/Auxiliary/Build/vcvars32.bat'
$build = 'call "{0}" >nul && cl.exe /nologo /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32 /Fotarget\oracle\control_node_value.obj tools\oracle\control_node_value.cpp /link /OUT:target\oracle\control-node-value.exe' -f $vcvars
& $env:ComSpec /d /c $build
if ($LASTEXITCODE -ne 0) { throw "Control node value oracle build failed with $LASTEXITCODE" }
