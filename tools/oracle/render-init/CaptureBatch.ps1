# Starts the scratch GOG copy under x86 CDB three times with batch\batch.cdb: windowed 800x600x32,
# fullscreen 800x600x32 and fullscreen 800x600x16 (Iron_3D.ini of the scratch copy is rewritten
# for each run and restored byte for byte afterwards). Each run records Ngi32 DllMain attach and
# CPU detection, the driver enumeration answers of every driver, the services display choices,
# the renderer construction, then quits from the menu through the shell quit 0x8df0(0) and
# records the shutdown down to Ngi32 DLL_PROCESS_DETACH. Prints the native.log paths.
# Keep this console in front: the game must be the foreground window (fullscreen needs it).
# Warning: on this machine the fullscreen runs left the desktop at 1024x768 after the game's
# RestoreDisplayMode at shutdown; restore the display mode by hand afterwards.
param(
    [string]$Cdb,
    [ValidateRange(1, 100000)][int]$Loops = 50,
    [ValidateRange(30, 3600)][int]$TimeoutSeconds = 300,
    [ValidateSet('windowed-800x600x32', 'fullscreen-800x600x32', 'fullscreen-800x600x16')][string[]]$Runs =
        @('windowed-800x600x32', 'fullscreen-800x600x32', 'fullscreen-800x600x16'),
    # Passes -hd: the game gets the normal process heap instead of the debug heap (baadf00d fill).
    [switch]$NormalHeap
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$exe = "$game\iron_3d.exe"
$ini = "$game\Iron_3D.ini"

function Get-ScratchGame { @(Get-Process iron_3d -ErrorAction SilentlyContinue | Where-Object Path -EQ $exe) }

function Assert-GameImages {
    $manifest = Get-Content "$repo\docs\reference\original-binaries.md"
    foreach ($name in 'iron_3d.exe', 'iron3d.dll', 'Ngi32.dll', 'services.dll', 'World3D.dll') {
        $hash = (Get-FileHash -LiteralPath "$game\$name" -Algorithm SHA256).Hash
        $row = '| `{0}` | {1} | `{2}` |' -f $name, (Get-Item "$game\$name").Length, $hash
        if ($manifest -notcontains $row) { throw "Wrong GOG image for $name." }
        $row
    }
}

function Set-IniValues([byte[]]$Original, [hashtable]$Values) {
    # Latin-1 maps every byte to one char, so the rest of the file (CRLF, CP1251) is kept as is.
    $latin1 = [Text.Encoding]::GetEncoding(28591)
    $text = $latin1.GetString($Original)
    foreach ($key in $Values.Keys) {
        $pattern = "(?m)^$key=[^\r\n]*"
        if (([regex]::Matches($text, $pattern)).Count -ne 1) { throw "Iron_3D.ini must hold exactly one $key line." }
        $text = [regex]::Replace($text, $pattern, "$key=$($Values[$key])")
    }
    [IO.File]::WriteAllBytes($ini, $latin1.GetBytes($text))
}

function Assert-Log([string]$Log) {
    $lines = Get-Content -LiteralPath $Log
    # Command echoes ("0:000> ...") repeat every marker; only output lines count.
    $output = @($lines | Where-Object { $_ -notmatch '^\d+:\d+> ' })
    $bad = @($output -match '==SECOND_CHANCE|Syntax error|Couldn''t resolve error|Command file execution failed|Numeric expression missing|Extra character error|Bad register error|Memory access error|Unable to set breakpoint')
    if ($bad.Count) { throw "CDB reported errors in $Log, first: $($bad[0])" }
    foreach ($marker in '==BATCH_READY', '==ARM NGI32', '==ARM services', '==ARM iron3d', '==ARM World3D',
        '==DLLMAIN reason=1', '==ATTACH_DONE', '==SVC niGetD3DDriverAmount',
        '==CTOR_DONE', '==CTOR_END', '==DISPLAY_MODE', '==INJECT_QUIT', '==EXE shell_run=0',
        '==IRON deleteSubsystems', '==NGI Release destroy', '==NGI 6580', '==NGI 9160', '==NGI DETACH CoUninitialize', '==EXIT_PROCESS') {
        if (!($output -match [regex]::Escape($marker))) { throw "Missing $marker in $Log" }
    }
    # ctor.cdb lists the breakpoints once every game module is loaded: all of them, none deferred.
    $start = [Array]::IndexOf($lines, '==BREAKPOINTS')
    $end = [Array]::IndexOf($lines, '==BREAKPOINTS_END')
    if ($start -lt 0 -or $end -lt $start) { throw "Missing breakpoint list in $Log" }
    $unresolved = @($lines[$start..$end] -match '^\s*\d+\s+[ed]u\s')
    if ($unresolved.Count) { throw "Unresolved breakpoint in ${Log}: $($unresolved[0])" }
    $listed = @($lines[$start..$end] -match '^\s*\d+\s+e\s').Count
    $defined = @(Get-Content (Join-Path (Split-Path $Log) '*.cdb') | Where-Object { $_ -match '^bp\d+ ' }).Count
    if ($listed -ne $defined) { throw "$listed of $defined breakpoints armed at CTOR_DONE in $Log" }
    # The loader unmaps a speculative view before CDB hears of it, so breakpoints armed there can fail
    # to be removed or inserted until ud.cdb clears them. A stop without a command (failed insertion)
    # is logged and resumed from stdin. Report both, they are not failures.
    $unexpected = @($output -match '^==UNEXPECTED_BREAK').Count
    $insert = @($output -match '^Unable to (insert|remove) breakpoint')
    if ($unexpected -or $insert.Count) { Write-Warning "$Log`: $unexpected unexpected stops, $($insert.Count) failed breakpoint writes$(if ($insert.Count) { ", first: $($insert[0])" })" }
}

if (Get-ScratchGame) { throw 'Close the running scratch copy first' }
if (!$Cdb) { $Cdb = Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe' }
if (!('FParkan.BatchWindow' -as [type])) {
    Add-Type -Namespace FParkan -Name BatchWindow -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool AllowSetForegroundWindow(int processId);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool IsIconic(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool ShowWindowAsync(System.IntPtr hwnd, int cmd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr hwnd);
'@
}
$images = @(Assert-GameImages)
$batch = (New-Item -ItemType Directory -Path "$repo\target\oracle\render-init-batch-$(Get-Date -Format yyyyMMdd-HHmmss)").FullName
if ($batch -match '\s') { throw "The batch folder must not contain spaces: $batch" }
$saved = [IO.File]::ReadAllBytes($ini)
$meta = @(
    "cdb $Cdb"
    "loops $Loops normal_heap $([bool]$NormalHeap)"
    "os $([Environment]::OSVersion.VersionString)"
    "ngitool_key $(Test-Path 'HKCU:\Software\Nikita\NgiTool')"
    "applied_dpi $((Get-ItemProperty 'HKCU:\Control Panel\Desktop\WindowMetrics' -ErrorAction SilentlyContinue).AppliedDPI)"
) + $images + @(Get-CimInstance Win32_VideoController | ForEach-Object {
    'gpu {0} | driver {1} | pnp {2} | {3}x{4}x{5}' -f $_.Name, $_.DriverVersion, $_.PNPDeviceID,
        $_.CurrentHorizontalResolution, $_.CurrentVerticalResolution, $_.CurrentBitsPerPixel })
[IO.File]::WriteAllLines("$batch\meta.txt", [string[]]$meta, [Text.Encoding]::ASCII)
[IO.File]::WriteAllBytes("$batch\Iron_3D.ini.original", $saved)

$configs = @{
    'windowed-800x600x32'   = @{ DISPLAY_WIDTH = 800; DISPLAY_HEIGHT = 600; BITDEPTH = 32; WINDOW_MODE = 1 }
    'fullscreen-800x600x32' = @{ DISPLAY_WIDTH = 800; DISPLAY_HEIGHT = 600; BITDEPTH = 32; WINDOW_MODE = 0 }
    'fullscreen-800x600x16' = @{ DISPLAY_WIDTH = 800; DISPLAY_HEIGHT = 600; BITDEPTH = 16; WINDOW_MODE = 0 }
}
try {
    foreach ($name in $Runs) {
        $run = (New-Item -ItemType Directory -Path "$batch\$name").FullName
        Set-IniValues $saved $configs[$name]
        Copy-Item -LiteralPath $ini "$run\Iron_3D.ini"
        foreach ($file in Get-ChildItem "$PSScriptRoot\batch\*.cdb") {
            $text = [IO.File]::ReadAllText($file.FullName)
            $text = $text.Replace('@RUNQ@', $run.Replace('\', '\\')).Replace('@RUN@', $run).Replace('@LOOPS@', "$Loops")
            # CDB misreads LF-only files run by $$< (it re-reads a line fragment), so write CRLF.
            $text = $text -replace '\r?\n', "`r`n"
            [IO.File]::WriteAllText("$run\$($file.Name)", $text, [Text.Encoding]::ASCII)
        }
        # Read by CDB only when it stops with no command to run: log the stop and go on.
        [IO.File]::WriteAllLines("$run\stdin.txt", [string[]](@('.echo ==UNEXPECTED_BREAK; .lastevent; r; g') * 500), [Text.Encoding]::ASCII)
        $arguments = @('-y', $run) + $(if ($NormalHeap) { @('-hd') } else { @() }) +
            @('-cf', "$run\batch.cdb", '-logo', "$run\native.log", "`"$exe`"")
        # Let the game take the foreground: services 0x14fb/0x155f and DirectDraw exclusive mode need it.
        [void][FParkan.BatchWindow]::AllowSetForegroundWindow(-1)
        $started = Get-Date
        # The game inherits the debugger's directory and reads .\iron_3d.ini relative to it.
        $debugger = Start-Process -FilePath $Cdb -ArgumentList $arguments -WorkingDirectory $game -WindowStyle Hidden `
            -RedirectStandardInput "$run\stdin.txt" -RedirectStandardOutput "$run\console.log" -RedirectStandardError "$run\errors.log" -PassThru
        # Without an open handle the Process object reports no exit code.
        $null = $debugger.Handle
        $deadline = $started.AddSeconds($TimeoutSeconds)
        while (!$debugger.WaitForExit(1000)) {
            if ((Get-Date) -gt $deadline) {
                Stop-Process -Id $debugger.Id -Force -ErrorAction SilentlyContinue
                Get-ScratchGame | Where-Object StartTime -GE $started | Stop-Process -Force -ErrorAction SilentlyContinue
                throw "CDB did not finish $name within $TimeoutSeconds s. See $run\native.log"
            }
            # The game renders only in the foreground: bring a minimized window back.
            foreach ($window in @(Get-ScratchGame | Where-Object StartTime -GE $started | ForEach-Object MainWindowHandle)) {
                if ($window -ne [IntPtr]::Zero -and [FParkan.BatchWindow]::IsIconic($window)) {
                    [void][FParkan.BatchWindow]::ShowWindowAsync($window, 9)
                    [void][FParkan.BatchWindow]::SetForegroundWindow($window)
                }
            }
        }
        if ($debugger.ExitCode -ne 0) { throw "CDB failed on $name (exit $($debugger.ExitCode)). See $run\console.log" }
        for ($i = 0; (Get-ScratchGame) -and $i -lt 50; $i++) { Start-Sleep -Milliseconds 200 }
        if (Get-ScratchGame) { throw "The scratch copy is still running after $name" }
        Assert-Log "$run\native.log"
        "$run\native.log"
    }
} finally {
    [IO.File]::WriteAllBytes($ini, $saved)
    if ([Convert]::ToBase64String($saved) -ne [Convert]::ToBase64String([IO.File]::ReadAllBytes($ini))) { throw "Iron_3D.ini was not restored. Original: $batch\Iron_3D.ini.original" }
}
