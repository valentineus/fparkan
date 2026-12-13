# Attaches x86 CDB to the running scratch GOG copy, records the renderer calls
# of 12 World3D stdRenderGame frames (frame.cdb) and prints the log path.
param([string]$Cdb)
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path "$PSScriptRoot\..\..\.."
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$p = @(Get-Process iron_3d | Where-Object Path -EQ "$game\iron_3d.exe")
if ($p.Count -ne 1) { throw 'Expected one running scratch copy' }
if (!$Cdb) { $Cdb = Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe' }
$run = New-Item -ItemType Directory -Path "$repo\target\oracle\frame-$(Get-Date -Format yyyyMMdd-HHmmss)"
Copy-Item "$PSScriptRoot\frame.cdb" $run
$d = Start-Process -FilePath $Cdb -ArgumentList @('-p', $p[0].Id, '-cf', 'frame.cdb', '-logo', 'native.log') `
    -WorkingDirectory $run -WindowStyle Hidden -RedirectStandardOutput "$run\console.log" -PassThru
$d.WaitForExit()
if ($d.ExitCode -ne 0) { throw "CDB failed. See $run\console.log" }
"$run\native.log"
