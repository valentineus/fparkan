# Starts the scratch GOG copy under x86 CDB, records the Ngi32 driver
# enumeration and renderer construction (launch.cdb, then part1.cdb when
# World3D's niCreate3DRender call returns) and prints the log path.
param([string]$Cdb)
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot\..\..\.."
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$p = @(Get-Process iron_3d -ErrorAction SilentlyContinue | Where-Object Path -EQ "$game\iron_3d.exe")
if ($p.Count -ne 0) { throw 'Close the running scratch copy first' }
if (!$Cdb) { $Cdb = Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe' }
$run = New-Item -ItemType Directory -Path "$repo\target\oracle\render-init-$(Get-Date -Format yyyyMMdd-HHmmss)"
# launch.cdb loads part1.cdb by a path relative to the run folder.
Copy-Item "$PSScriptRoot\launch.cdb", "$PSScriptRoot\part1.cdb" $run
$d = Start-Process -FilePath $Cdb -ArgumentList @('-cf', 'launch.cdb', '-logo', 'native.log', "`"$game\iron_3d.exe`"") `
    -WorkingDirectory $run -WindowStyle Hidden -RedirectStandardOutput "$run\console.log" -PassThru
$d.WaitForExit()
if ($d.ExitCode -ne 0) { throw "CDB failed. See $run\console.log" }
"$run\native.log"
