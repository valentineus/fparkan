# Starts the scratch GOG copy (windowed only) under x86 CDB with batch.cdb and records the Ngi32
# renderer resources of one AutoDemo run: renderer slots +0x38/+0x70/+0x3c/+0x58/+0x24 with their
# callers and results, the mip upload 0xf9b0 (Lock and GetAttachedSurface results), the lockable
# texture lock 0x107b0, the Ngi32 state after startup (dispatch [0x3a19c], format rows, driver record,
# renderer +0xf8), and a window of @FRAMES@ World3D frames from the first stdRenderGame with every
# device call of 0x8bf0/0x8750/0x8680/0x8700/0x7470/0x7170/0x75e0/0x7740/0x7b40/0x8090/0x8b20.
#
# Resource libraries, lightmaps and mission change (armed for the whole run, outside the frame window,
# so -Frames can be as small as 1 when only these are wanted). Every string follows its record as
# ==STR key=text. summarize.py lists them in order.
#   Ngi32 (bp120-138): ==RES_OPEN (niOpenResFileEx 0x11a80 path, flags, caller) and ==RES_OPEN_RET
#     (site 11bf8 cache hit with the new count, 11cda new library followed by ==RES_NEW, 11ced failure),
#     ==RES_RESOLVE / ==RES_RESOLVE_RET (path object 0x118d0, site 1193e found, 119ed not found),
#     ==RES_EVICT (idle kept library freed at 0x11b08), ==RES_RELEASE (0x12060, count before),
#     ==RES_INMEM / ==RES_INMEM_RET (niOpenResInMem 0x11cf0), ==RES_COPY (CopyEntry 0x12010),
#     ==RES_GETPATH / ==RES_GETPATH_RET (niGetResPath 0x11700), ==RES_SETPATHS with ==STR dir= lines
#     (0x11800, respaths.cdb), ==RES_PATH_RELEASE (0x11770, count before).
#   World3D (bp510-522): ==LM_LOAD (lightmap 0x4cb0 ECX name, EDX flags) and ==LM_RET (site 4cf9 not
#     in lightmap.lib, 4d5c slot reused, 4d75 bad name, 4e43 new slot, with the slot fields), the
#     texture itself is the ==S38 call with ret World3D 0x4e27, ==MATMGR_LOAD / ==MATMGR_LOAD_RET
#     (LoadMatManager 0x2aa0, ret AniMesh 0x329f is the AniMesh 0x2ff0 call @0x329a), ==MATMGR_OPEN
#     (0x3b10 res and wear names), ==MATMGR_RELEASE (0x2d10, manager count before), ==LM_RELEASE
#     (@0x2e66, the lightmap texture released), ==W3D_CLOSE_GAME (stdCloseGame 0x14390),
#     ==W3D_CLOSE_13680 (0x13680).
#   iron3d (bp457-458): ==GAME_LOOP (game loop 0x5eb70 entry, run count, demo flag) and
#     ==GAME_LOOP_END (its return @0x5cb9f), ==DEMO_END and ==DEMO_RESTART (see -DemoRuns).
#
# -DemoSeconds after the first stdRenderGame (the window counts in it) batch.cdb arms the quit
# (==QUIT_ARMED). The AutoDemo mission loop (iron3d 0x5eb70) does not pass the shell loop head 0x8f44,
# so this script then posts Escape to the game window (WM_KEYDOWN/WM_KEYUP, every 10 s while the last
# of ==QUIT_ARMED/==GAME_LOOP_END/==INJECT_QUIT is ==QUIT_ARMED): AutoDemo returns to the menu.
# AutoDemo plays only MISSIONS\Autodemo.00 and ends only on Escape (or a mission end condition), so a
# mission change is a second AutoDemo run: with -DemoRuns 2 (default) the first return only logs
# ==DEMO_END, the exe reruns the shell, its new main menu starts AutoDemo again after demo_run_interval
# (60 s in ui\shell_ctrls.cfg) and that run is again ended after -DemoSeconds (from its ==GAME_LOOP).
# After the last run CDB calls the iron3d shell quit 0x8df0(0) at 0x8f44 and records the shutdown down
# to the process exit. Leave the game without other input: AutoDemo starts from the menu timer.
# The game renders only in the foreground: this script restores a minimized window.
# Never run fullscreen: Iron_3D.ini of the scratch copy must already say WINDOW_MODE=1 (checked, not
# rewritten), because a fullscreen run changes the desktop display mode.
param(
    [string]$Cdb,
    [ValidateRange(1, 300)][int]$Frames = 30,
    [ValidateRange(10, 600)][int]$DemoSeconds = 90,
    # AutoDemo runs before the quit: 2 records stdCloseGame, the material manager releases and the
    # library cache between two loads of the AutoDemo mission (adds ~60 s of menu, a load and DemoSeconds).
    [ValidateRange(1, 3)][int]$DemoRuns = 2,
    # The window logs about 5000 records per frame (20-100 s per frame on this machine): 30 frames take ~20 min.
    [ValidateRange(60, 7200)][int]$TimeoutSeconds = 2700,
    # Without it CDB passes -hd: the game gets the normal process heap, as outside the debugger.
    [switch]$DebugHeap
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..\..").Path
$game = (Resolve-Path "$repo\target\shadow-probe\Parkan - Iron Strategy").Path
$exe = "$game\iron_3d.exe"
$ini = "$game\Iron_3D.ini"

function Get-ScratchGame { @(Get-Process iron_3d -ErrorAction SilentlyContinue | Where-Object Path -EQ $exe) }

function Assert-GameImages {
    $manifest = Get-Content "$repo\docs\reference\original-binaries.md"
    foreach ($name in 'iron_3d.exe', 'iron3d.dll', 'Ngi32.dll', 'World3D.dll', 'Terrain.dll', 'services.dll') {
        $hash = (Get-FileHash -LiteralPath "$game\$name" -Algorithm SHA256).Hash
        $row = '| `{0}` | {1} | `{2}` |' -f $name, (Get-Item "$game\$name").Length, $hash
        if ($manifest -notcontains $row) { throw "Wrong GOG image for $name." }
        $row
    }
}

# The last 256 KB of the log (it grows to tens of MB): enough to see the latest markers.
function Get-LogTail([string]$Path) {
    if (!(Test-Path -LiteralPath $Path)) { return '' }
    $stream = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
    try {
        $count = [Math]::Min($stream.Length, 262144)
        [void]$stream.Seek(-$count, 'End')
        $bytes = New-Object byte[] $count
        [void]$stream.Read($bytes, 0, $count)
        [Text.Encoding]::GetEncoding(28591).GetString($bytes)
    } finally { $stream.Dispose() }
}

function Assert-Windowed {
    $latin1 = [Text.Encoding]::GetEncoding(28591)
    $text = $latin1.GetString([IO.File]::ReadAllBytes($ini))
    $lines = @([regex]::Matches($text, '(?m)^WINDOW_MODE=([^\r\n]*)'))
    if ($lines.Count -ne 1 -or $lines[0].Groups[1].Value.Trim() -ne '1') {
        throw "Iron_3D.ini of the scratch copy must hold exactly one WINDOW_MODE=1 line (windowed only)."
    }
}

if (Get-ScratchGame) { throw 'Close the running scratch copy first' }
Assert-Windowed
if (!$Cdb) { $Cdb = Join-Path (Get-AppxPackage Microsoft.WinDbg).InstallLocation 'x86\cdb.exe' }
if (!('FParkan.ResourceWindow' -as [type])) {
    Add-Type -Namespace FParkan -Name ResourceWindow -MemberDefinition @'
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool AllowSetForegroundWindow(int processId);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool IsIconic(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool ShowWindowAsync(System.IntPtr hwnd, int cmd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool SetForegroundWindow(System.IntPtr hwnd);
[System.Runtime.InteropServices.DllImport("user32.dll")]
public static extern bool PostMessageA(System.IntPtr hwnd, uint msg, System.IntPtr wParam, System.IntPtr lParam);
'@
}
$images = @(Assert-GameImages)
$run = (New-Item -ItemType Directory -Path "$repo\target\oracle\layer1\render-vtable\capture-$(Get-Date -Format yyyyMMdd-HHmmss)").FullName
if ($run -match '\s') { throw "The run folder must not contain spaces: $run" }
$meta = @(
    "cdb $Cdb"
    "frames $Frames demo_seconds $DemoSeconds demo_runs $DemoRuns debug_heap $([bool]$DebugHeap)"
    "os $([Environment]::OSVersion.VersionString)"
) + $images + @(Get-CimInstance Win32_VideoController | ForEach-Object {
    'gpu {0} | driver {1} | {2}x{3}x{4}' -f $_.Name, $_.DriverVersion,
        $_.CurrentHorizontalResolution, $_.CurrentVerticalResolution, $_.CurrentBitsPerPixel })
[IO.File]::WriteAllLines("$run\meta.txt", [string[]]$meta, [Text.Encoding]::ASCII)
Copy-Item -LiteralPath $ini "$run\Iron_3D.ini"
foreach ($file in Get-ChildItem "$PSScriptRoot\*.cdb") {
    $text = [IO.File]::ReadAllText($file.FullName)
    $text = $text.Replace('@RUNQ@', $run.Replace('\', '\\')).Replace('@RUN@', $run)
    $text = $text.Replace('@FRAMES@', "$Frames").Replace('@DEMOMS@', "$($DemoSeconds * 1000)")
    $text = $text.Replace('@DEMORUNS@', "$DemoRuns")
    # CDB misreads LF-only files run by $$< (it re-reads a line fragment), so write CRLF.
    $text = $text -replace '\r?\n', "`r`n"
    [IO.File]::WriteAllText("$run\$($file.Name)", $text, [Text.Encoding]::ASCII)
}
# Read by CDB only when it stops with no command to run: log the stop and go on.
[IO.File]::WriteAllLines("$run\stdin.txt", [string[]](@('.echo ==UNEXPECTED_BREAK; .lastevent; r; g') * 500), [Text.Encoding]::ASCII)
$arguments = @('-y', $run) + $(if ($DebugHeap) { @() } else { @('-hd') }) +
    @('-cf', "$run\batch.cdb", '-logo', "$run\native.log", "`"$exe`"")
[void][FParkan.ResourceWindow]::AllowSetForegroundWindow(-1)
$started = Get-Date
# The game inherits the debugger's directory and reads .\iron_3d.ini relative to it.
$debugger = Start-Process -FilePath $Cdb -ArgumentList $arguments -WorkingDirectory $game -WindowStyle Hidden `
    -RedirectStandardInput "$run\stdin.txt" -RedirectStandardOutput "$run\console.log" -RedirectStandardError "$run\errors.log" -PassThru
$null = $debugger.Handle
$deadline = $started.AddSeconds($TimeoutSeconds)
$escaping = $false
$injected = $false
$escapeAt = [DateTime]::MinValue
while (!$debugger.WaitForExit(1000)) {
    if ((Get-Date) -gt $deadline) {
        Stop-Process -Id $debugger.Id -Force -ErrorAction SilentlyContinue
        Get-ScratchGame | Where-Object StartTime -GE $started | Stop-Process -Force -ErrorAction SilentlyContinue
        throw "CDB did not finish within $TimeoutSeconds s. See $run\native.log"
    }
    foreach ($window in @(Get-ScratchGame | Where-Object StartTime -GE $started | ForEach-Object MainWindowHandle)) {
        if ($window -ne [IntPtr]::Zero -and [FParkan.ResourceWindow]::IsIconic($window)) {
            [void][FParkan.ResourceWindow]::ShowWindowAsync($window, 9)
            [void][FParkan.ResourceWindow]::SetForegroundWindow($window)
        }
    }
    if (!$injected) {
        $tail = Get-LogTail "$run\native.log"
        # The latest of these markers decides: Escape only while a quit is armed and the game loop runs.
        $markers = [regex]::Matches($tail, '(?m)^==(QUIT_ARMED|GAME_LOOP_END|INJECT_QUIT)\b')
        if ($markers.Count) {
            $last = $markers[$markers.Count - 1].Groups[1].Value
            $injected = $last -eq 'INJECT_QUIT'
            $escaping = $last -eq 'QUIT_ARMED'
        }
        if ($escaping -and !$injected -and (Get-Date) -gt $escapeAt) {
            foreach ($window in @(Get-ScratchGame | Where-Object StartTime -GE $started | ForEach-Object MainWindowHandle)) {
                if ($window -ne [IntPtr]::Zero) {
                    [void][FParkan.ResourceWindow]::PostMessageA($window, 0x100, [IntPtr]0x1B, [IntPtr]0x00010001)
                    Start-Sleep -Milliseconds 150
                    [void][FParkan.ResourceWindow]::PostMessageA($window, 0x101, [IntPtr]0x1B, [IntPtr]([int]-1073676287))
                    Write-Host "Posted Escape to end AutoDemo"
                }
            }
            $escapeAt = (Get-Date).AddSeconds(10)
        }
    }
}
if ($debugger.ExitCode -ne 0) { throw "CDB failed (exit $($debugger.ExitCode)). See $run\console.log" }
for ($i = 0; (Get-ScratchGame) -and $i -lt 50; $i++) { Start-Sleep -Milliseconds 200 }
if (Get-ScratchGame) { throw "The scratch copy is still running. See $run\native.log" }
$lines = Get-Content -LiteralPath "$run\native.log"
$output = @($lines | Where-Object { $_ -notmatch '^\d+:\d+> ' })
$expected = @('==BATCH_READY', '==ARM NGI32', '==CTOR_DONE', '==WINDOW_START', '==WINDOW_END',
    '==QUIT_ARMED', '==INJECT_QUIT', '==IRON deleteSubsystems', '==EXIT_PROCESS', '==GAME_LOOP ', '==GAME_LOOP_END',
    '==RES_OPEN ', '==RES_OPEN_RET', '==RES_RELEASE', '==LM_LOAD', '==LM_RET', '==MATMGR_LOAD ', '==W3D_CLOSE_GAME')
if ($DemoRuns -gt 1) { $expected += @('==DEMO_END', '==DEMO_RESTART', '==MATMGR_RELEASE') }
foreach ($marker in $expected) {
    if (!($output -match [regex]::Escape($marker))) { Write-Warning "Missing $marker in $run\native.log" }
}
$bad = @($output -match '==SECOND_CHANCE|Syntax error|Couldn''t resolve error|Numeric expression missing|Extra character error|Bad register error|Unable to set breakpoint')
if ($bad.Count) { Write-Warning "CDB reported $($bad.Count) errors, first: $($bad[0])" }
& python "$PSScriptRoot\summarize.py" "$run\native.log" "$run\summary.txt"
"$run\native.log"
