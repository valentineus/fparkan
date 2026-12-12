# PowerShell 7. Attach only to the running scratch copy, before the demo starts.
param(
    [Parameter(Mandatory, ParameterSetName='Live')][int]$GameProcessId,
    [Parameter(Mandatory, ParameterSetName='Live')][long]$StartUtcTicks,
    [Parameter(ParameterSetName='Live')][string]$Cdb,
    [switch]$NgiEntries,
    [Parameter(Mandatory, ParameterSetName='Replay')][string]$NativeLog,
    [Parameter(Mandatory, ParameterSetName='Replay')][string]$OutputPath
)

$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$images = 'World3D.dll', 'Behavior.dll', 'Terrain.dll', 'iron3d.dll', 'AniMesh.dll', 'Control.dll', 'MisLoad.dll', 'ai.dll'
if ($NgiEntries) { $images += 'Ngi32.dll' }

function Assert-GameImages {
    $manifest = Get-Content "$repo\docs\reference\original-binaries.md"
    foreach ($name in @('iron_3d.exe') + $images) {
        $hash = (Get-FileHash -LiteralPath "$game\$name" -Algorithm SHA256).Hash
        $row = '| `{0}` | {1} | `{2}` |' -f $name, (Get-Item "$game\$name").Length, $hash
        if ($manifest -notcontains $row) { throw "Wrong GOG image for $name." }
    }
}

function Get-GameBases {
    $process = Get-Process -Id $GameProcessId
    if ($process.Path -ne "$game\iron_3d.exe" -or $process.StartTime.ToUniversalTime().Ticks -ne $StartUtcTicks) {
        throw 'Expected the original scratch process and its exact start time.'
    }
    Assert-GameImages
    foreach ($name in @('iron_3d.exe') + $images) {
        $loaded = @($process.Modules | Where-Object ModuleName -EQ $name)
        if ($loaded.Count -ne 1 -or $loaded[0].FileName -ne "$game\$name") {
            throw "Expected one loaded scratch image for $name."
        }
        if ($name -ne 'iron_3d.exe') { '{0:x8}' -f $loaded[0].BaseAddress.ToInt64() }
    }
}

function Get-NgiEntryCommands([string]$Base) {
    $rows = Import-Csv -LiteralPath "$repo\docs\reference\ledger\Ngi32.dll.tsv" -Delimiter ([char]9)
    $entries = @($rows | Where-Object class -EQ engine)
    if (!$entries.Count -or $Base -notmatch '^[0-9a-f]{8}$') { throw 'Missing Ngi32 engine entries or base.' }
    $seen = @{}
    foreach ($row in $entries) {
        if ($row.rva -cnotmatch '^0x[0-9a-f]{8}$' -or $seen.ContainsKey($row.rva) -or
            [int]$row.rva -lt 0x1000 -or [int]$row.rva -gt 0x30904) { throw "Invalid Ngi32 RVA $($row.rva)" }
        $seen[$row.rva] = $true
        'bp /1 0x{0}+{1} ".printf \"NGI_ENTRY {1} %08x\n\", @$t1; gc"' -f $Base, $row.rva
    }
}

function Split-AutoDemoLog([string[]]$Lines) {
    # CDB breakpoint commands can join several records with spaces. Checksum
    # diagnostics can also interrupt an individual record between its fields.
    $body = ($Lines -join "`n") -replace '(?m)\*\*\* WARNING: Unable to verify checksum for [^\n]+\n', ''
    $body -csplit '(?m)\n| +(?=NGI_ENTRY |ModLoad: |(?:REGISTER|ARMED|FIRST_RAND|START_CLOCK|SPAWN|TICK) [0-9a-fA-F]{8}(?: |$))'
}

function Get-NgiObservations([string[]]$Lines, $Base, $TickCount) {
    $hits = @($Lines -cmatch '^NGI_ENTRY ')
    $expected = @(Get-NgiEntryCommands $Base)
    $armed = @($Lines -cmatch '> bp /1 .*NGI_ENTRY ' -creplace '^.*?> ', '')
    if (!$hits.Count -or $armed.Count -ne $expected.Count -or
        (Compare-Object $expected $armed -CaseSensitive -SyncWindow 0) -or
        ($Lines -match 'breakpoint error|unable to insert breakpoint|too many breakpoints|syntax error')) {
        throw 'Incomplete Ngi32 breakpoint list or missing observations.'
    }
    $remaining = @{}
    foreach ($command in $expected) {
        if ($command -cmatch 'NGI_ENTRY (0x[0-9a-f]{8}) ') { $remaining[$Matches[1]] = $true }
    }
    $tick = 0
    foreach ($hit in $hits) {
        if ($hit -cnotmatch '^NGI_ENTRY (0x[0-9a-f]{8}) ([0-9a-fA-F]{8}) *$' -or
            !$remaining.ContainsKey($Matches[1])) { throw "Invalid Ngi32 observation: $hit" }
        $remaining.Remove($Matches[1])
        $next = [Convert]::ToUInt32($Matches[2], 16)
        if ($next -lt $tick -or $next -gt $TickCount) { throw "Invalid Ngi32 tick: $hit" }
        $tick = $next
        $hit.TrimEnd()
    }
}

function ConvertTo-AutoDemoRecords([string[]]$Lines) {
    $word = '[0-9a-fA-F]{8}'
    $path = '(?i:units/units/autodemo/[a-z0-9_.-]+\.dat)'
    $pending = $null
    foreach ($line in $Lines) {
        if ($line -cmatch "^SPAWN ($word $word $word $path) *$") {
            if ($null -eq $pending) { throw 'SPAWN outside a completed tick.' }
            $pending.Add("SPAWN $($Matches[1])")
            continue
        }
        if ($line -cmatch '^SPAWN') {
            throw "Invalid SPAWN record in $line"
        }
        if ($line -match $path) { throw "Orphaned AutoDemo path in $line" }
        if ($line -cmatch '^TICK ') {
            if ($null -ne $pending) {
                'SPAWNS {0:x8}' -f $pending.Count
                $pending
                $pending = $null
            }
            $line
        } elseif ($line -ceq 'END') {
            if ($null -ne $pending) { throw 'Duplicate END.' }
            $pending = [Collections.Generic.List[string]]::new()
            $line
        } elseif ($line -cmatch '^(CLOCK |INPUT |KEYBOARD |KEYS |MANUAL |RNG |AI_RNG |GROUP |SLOT )') {
            $line
        }
    }
    if ($null -eq $pending -or $pending.Count) { throw 'Missing final snapshot after SPAWN.' }
    'SPAWNS 00000000'
}

function Export-AutoDemoTrace($Log, $Bases, $OutputPath) {
    $lines = Get-Content -LiteralPath $Log
    # start.cdb prints six bases. MisLoad also appears in CDB's initial module list.
    $loaded = @(foreach ($name in $images) {
        $path = [regex]::Escape("$game\$name")
        $records = @($lines -match "^ModLoad: [0-9a-f]{8} [0-9a-f]{8}\s+$path$")
        if ($records.Count -ne 1) { throw "Expected exactly one ModLoad for $name." }
        ($records[0] -split '\s+')[1]
    })
    if (($Bases -and ($Bases -join ' ') -ne ($loaded -join ' ')) -or
        $lines -notcontains ('MODULES ' + ($loaded[0..5] -join ' ')) -or $lines -notcontains 'Detached') {
        throw 'Incorrect module bases or incomplete debugger detach.'
    }
    $lines = @(Split-AutoDemoLog $lines)
    $initial = @($lines -cmatch '^START_CLOCK [0-9a-fA-F]{8}$')
    $records = @(ConvertTo-AutoDemoRecords $lines)
    if (@($records -cmatch '^SPAWN ').Count -lt 2) { throw 'Missing AutoDemo reinforcement markers.' }
    $count = @($records -cmatch '^TICK ').Count
    if ($initial.Count -ne 1 -or $count -lt 16 -or $count -gt 48 -or @($records -ceq 'END').Count -ne $count) {
        throw 'Incomplete AutoDemo trace.'
    }
    $version = 2
    $startup = @()
    if ($Bases -or ($lines -cmatch '^AI_BASE ') -or ($records -cmatch '^AI_RNG ')) {
        if ($lines -notcontains "AI_BASE $($loaded[7])" -or
            @($records -cmatch '^AI_RNG [0-9a-fA-F]{8}$').Count -ne $count) {
            throw 'Incomplete AI RNG observations or wrong ai.dll base.'
        }
        $startup = @($lines -cmatch '^(?:INITIAL_RNG |FIRST_RAND |(?:ARMED|REGISTER) 00000000 )')
        if (@($startup -cmatch '^INITIAL_RNG ').Count -ne 1 -or
            @($startup -cmatch '^FIRST_RAND ').Count -ne 1 -or
            !($startup -cmatch '^REGISTER ') -or !($startup -cmatch '^ARMED ')) {
            throw 'Missing RNG observations before the first walk.'
        }
        $version = 3
    }
    if ($Bases -or ($records -cmatch '^(KEYBOARD |KEYS |MANUAL )')) {
        if ($version -ne 3 -or @($records -cmatch '^KEYBOARD [0-9a-fA-F]{8}$').Count -ne $count -or
            @($records -cmatch '^KEYS( [0-9a-fA-F]{8}){8}$').Count -ne 25 * $count) {
            throw 'Incomplete World3D input observations.'
        }
        $version = 4
    }
    $header = @("TERRAIN_BASE $($loaded[2])", "ANIMESH_BASE $($loaded[4])", "MISLOAD_BASE $($loaded[6])") +
        $startup + @($initial[0], ('FPARKAN-AUTODEMO-{0} {1:x8}' -f $version,$count))
    if ($NgiEntries) {
        $hits = @(Get-NgiObservations $lines $loaded[8] $count)
        [IO.File]::WriteAllLines("$OutputPath.entries", [string[]]$hits, [Text.Encoding]::ASCII)
    }
    [IO.File]::WriteAllLines($OutputPath, [string[]]($header + $records), [Text.Encoding]::ASCII)
}

if ($PSCmdlet.ParameterSetName -eq 'Replay') {
    if (Test-Path -LiteralPath $OutputPath) { throw 'Choose a new output file.' }
    Assert-GameImages
    if ($NgiEntries -and (Test-Path -LiteralPath "$OutputPath.entries")) { throw 'Choose a new entries file.' }
    Export-AutoDemoTrace $NativeLog $null $OutputPath
    return $OutputPath
}
if (!$Cdb) { $Cdb = Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe' }
$bases = @(Get-GameBases)
$run = New-Item -ItemType Directory -Path "$repo\target\oracle\autodemo-$(Get-Date -Format yyyyMMdd-HHmmss)"
foreach ($file in 'start.cdb', 'tick.cdb') {
    $commands = foreach ($line in Get-Content "$PSScriptRoot\$file") {
        if ($NgiEntries -and $file -eq 'start.cdb' -and $line -eq '.echo READY') {
            Get-NgiEntryCommands $bases[8]
        }
        $line
    }
    [IO.File]::WriteAllLines("$run\$file", [string[]]$commands, [Text.Encoding]::ASCII)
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
