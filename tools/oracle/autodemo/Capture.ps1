# PowerShell 7. Attach only to the running scratch copy, before the demo starts.
param(
    [Parameter(Mandatory)][int]$GameProcessId,
    [Parameter(Mandatory)][long]$StartUtcTicks,
    [string]$Cdb = (Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe')
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$images = 'World3D.dll', 'Behavior.dll', 'Terrain.dll', 'iron3d.dll', 'AniMesh.dll', 'Control.dll'

function Get-GameBases {
    $process = Get-Process -Id $GameProcessId
    if ($process.Path -ne "$game\iron_3d.exe" -or $process.StartTime.ToUniversalTime().Ticks -ne $StartUtcTicks) {
        throw 'Expected the original scratch process and its exact start time.'
    }
    $manifest = Get-Content "$repo\docs\reference\original-binaries.md"
    foreach ($name in @('iron_3d.exe') + $images) {
        $loaded = @($process.Modules | Where-Object ModuleName -EQ $name)
        if ($loaded.Count -ne 1 -or $loaded[0].FileName -ne "$game\$name") {
            throw "Expected one loaded scratch image for $name."
        }
        $hash = (Get-FileHash -LiteralPath $loaded[0].FileName -Algorithm SHA256).Hash
        $row = '| `{0}` | {1} | `{2}` |' -f $name, (Get-Item $loaded[0].FileName).Length, $hash
        if ($manifest -notcontains $row) { throw "Wrong GOG image for $name." }
        if ($name -ne 'iron_3d.exe') { '{0:x8}' -f $loaded[0].BaseAddress.ToInt64() }
    }
}

function Export-AutoDemoTrace($Log, $Bases, $OutputPath) {
    $lines = Get-Content -LiteralPath $Log
    if ($lines -notcontains ('MODULES ' + ($Bases -join ' ')) -or $lines -notcontains 'Detached') {
        throw 'Incorrect module bases or incomplete debugger detach.'
    }
    # CDB can insert a checksum warning in a %ma print or append the next record
    # to the same line. Keep the TICK suffix; never drop a partial snapshot.
    $spawn = [regex]::Matches(($lines -join [Environment]::NewLine), '(?i)\bunits/units/autodemo/[\w.-]+\.dat\b')
    if ($spawn.Count -lt 2) { throw 'Missing AutoDemo reinforcement markers.' }
    $initial = @($lines -cmatch '^START_CLOCK [0-9a-fA-F]{8}$')
    $records = @(foreach ($line in $lines) {
        if ($line -cmatch '(?:^| )(TICK .+)$') { $Matches[1] }
        elseif ($line -cmatch '^(CLOCK |INPUT |RNG |GROUP |SLOT |END$)') { $line }
    })
    $count = @($records -cmatch '^TICK ').Count
    if ($initial.Count -ne 1 -or $count -lt 16 -or $count -gt 48 -or @($records -ceq 'END').Count -ne $count) {
        throw 'Incomplete AutoDemo trace.'
    }
    $header = @("TERRAIN_BASE $($Bases[2])", $initial[0], ('FPARKAN-AUTODEMO-1 {0:x8}' -f $count))
    [IO.File]::WriteAllLines($OutputPath, [string[]]($header + $records), [Text.Encoding]::ASCII)
}

$bases = @(Get-GameBases)
$run = New-Item -ItemType Directory -Path "$repo\target\oracle\autodemo-$(Get-Date -Format yyyyMMdd-HHmmss)"
foreach ($file in 'start.cdb', 'tick.cdb') {
    [IO.File]::WriteAllLines("$run\$file", [string[]](Get-Content "$PSScriptRoot\$file"), [Text.Encoding]::ASCII)
}
$debugger = Start-Process -FilePath $Cdb -ArgumentList @('-y', '.', '-p', $GameProcessId, '-cf', 'start.cdb', '-logo', 'native.log') `
    -WorkingDirectory $run -WindowStyle Hidden -RedirectStandardOutput "$run\console.log" `
    -RedirectStandardError "$run\errors.log" -PassThru
Write-Host "CDB PID $($debugger.Id), recording in $run"
$debugger.WaitForExit()
if ($debugger.ExitCode -ne 0) { throw "CDB failed. See $run\console.log" }
if ((Get-GameBases) -join ' ' -ne ($bases -join ' ')) { throw 'The game images changed during capture.' }
Export-AutoDemoTrace "$run\native.log" $bases "$run\autodemo.trace"
"$run\autodemo.trace"
