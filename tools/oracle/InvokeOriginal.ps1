param(
    [Parameter(Mandatory)]
    [ValidatePattern('^(?:[a-zA-Z0-9][a-zA-Z0-9_.-]*\.dll|iron_3d\.exe)$')]
    [string]$Module,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{1,8}$')]
    [string]$Entry,

    [Parameter(Mandatory)]
    [ValidatePattern('^[a-fA-F0-9]{1,8}$')]
    [string]$MemoryRva,

    [Parameter(Mandatory)]
    [string]$GogRoot,

    [ValidateSet('sincos', 'ftol', 'round', 'uintpair', 'global', 'ngidispatch', 'ngibits', 'angles', 'dimensions', 'polygon', 'vertices',
        'rngseed', 'rngspan', 'fxrng', 'aistatus', 'aiproblem', 'trfgroups', 'trfrow', 'anislot', 'anistage', 'worldclock', 'worldregistry', 'worldinput', 'joyrange', 'joypeek', 'launcher', 'controlsettings', 'effectsettings',
        'netdialog', 'fxepoch', 'fxrestart', 'controldevices', 'frnd', 'controlword', 'objectkind', 'material', 'satellite', 'commandlink', 'nres', 'rsli', 'camera', 'btimer', 'bprofile', 'controlresource',
        'segmentplane', 'anivector', 'aniscale', 'aniplane', 'pointpoly', 'anitriangle', 'missionresult', 'ngimatrix', 'variation', 'uirect', 'unitcost', 'lzhtree', 'lzss', 'tfnt', 'aicondition', 'terrainsettings', 'sunparams', 'pointprojection',
        'allmul', 'allshl', 'exp2stack', 'crtmemcmp', 'crtstrcmp', 'crtstrncmp', 'normal', 'bcurve', 'btoken', 'bunary', 'cxxthrow', 'calendar',
        'aifload', 'aifclass', 'aicw', 'airestore', 'ainancode', 'aiparity', 'bstring', 'bvalue', 'exitlist', 'expfraction', 'expzero',
        'divcore', 'divpair', 'divsave', 'divswitch', 'divmemory', 'remcore', 'rempair', 'rementry',
        'op9cap', 'op9quad', 'op9init', 'ngireturn', 'ngitexture', 'ngirows', 'ngiproject', 'ngidraw', 'netquery', 'joyquery', 'joydevice', 'ngifast', 'ngirender', 'ngitexel', 'ngistartup', 'ngiconstruct', 'controlcameramotion', 'controltimeline', 'controltimelineinverse', 'controltimelineinit', 'controltimelinetarget', 'controltimelinedeadline', 'controlglobals')]
    [string]$Abi
)

$ErrorActionPreference = 'Stop'
if ([IntPtr]::Size -ne 4) {
    throw 'InvokeOriginal.ps1 requires 32-bit Windows PowerShell.'
}
if ($Module -eq 'iron_3d.exe' -or $Abi -eq 'launcher') {
    $code = [Convert]::ToInt32($Entry, 16)
    $data = [Convert]::ToInt32($MemoryRva, 16)
    $init = !$Abi -and $code -eq 0x1000 -and $data -eq 0x654c
    $load = $Abi -eq 'launcher' -and $code -eq 0x1080 -and $data -eq 0x66a8
    if ($Module -ne 'iron_3d.exe' -or !($init -or $load)) {
        throw 'iron_3d.exe requires 0x1000/0x654c (no ABI) or 0x1080/0x66a8 (launcher).'
    }
}
if ($Abi -in 'frnd', 'controlword') {
    $expected = if ($Abi -eq 'frnd') { 0x34d21 } else { 0x34e94 }
    if ($Module -ne 'Control.dll' -or [Convert]::ToInt32($Entry, 16) -ne $expected -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw ('{0} requires Control.dll RVA 0x{1:x} and no global memory.' -f $Abi, $expected)
    }
}
if ($Abi -eq 'controldevices' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -notin 0x8830, 0x2c390, 0x2c3a0, 0x2c3c0, 0x2ea80 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0x3ccc8)) {
    throw 'controldevices requires a Control.dll device table entry and memory RVA 0x3ccc8.'
}
if ($Abi -in 'fxepoch', 'fxrestart') {
    $expected = if ($Abi -eq 'fxepoch') { 0x7b00 } else { 0x7b40 }
    if ($Module -ne 'Effect.dll' -or [Convert]::ToInt32($Entry, 16) -ne $expected -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw ('{0} requires Effect.dll RVA 0x{1:x} and no global memory.' -f $Abi, $expected)
    }
}
if ($Abi -eq 'joyquery' -and ($Module -ne 'Joystick.dll' -or
    [Convert]::ToInt32($Entry, 16) -notin 0x1000, 0x1440 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0x6360)) {
    throw 'joyquery requires Joystick.dll RVA 0x1000 or 0x1440 and memory RVA 0x6360.'
}
if ($Abi -eq 'joydevice' -and ($Module -ne 'Joystick.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x14a0 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0x6360)) {
    throw 'joydevice requires Joystick.dll RVA 0x14a0 and memory RVA 0x6360.'
}
if ($Abi -eq 'netquery' -and ($Module -ne 'Net.dll' -or
    [Convert]::ToInt32($Entry, 16) -notin 0x4ac0, 0x6150 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0xe6d8)) {
    throw 'netquery requires Net.dll RVA 0x4ac0 or 0x6150 and vtable RVA 0xe6d8.'
}
if ($Abi -eq 'netdialog' -and ($Module -ne 'Net.dll' -or
    [Convert]::ToInt32($Entry, 16) -notin 0x1e70, 0x1eb0 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0x10044)) {
    throw 'netdialog requires Net.dll RVA 0x1e70 or 0x1eb0 and memory RVA 0x10044.'
}
if ($Abi -in 'controlsettings', 'effectsettings') {
    $code = [Convert]::ToInt32($Entry, 16)
    $data = [Convert]::ToInt32($MemoryRva, 16)
    if ($Abi -eq 'controlsettings') {
        if ($Module -ne 'Control.dll' -or $code -notin 0x32260, 0x32d74 -or $data -ne 0x42474) {
            throw 'controlsettings requires Control.dll RVA 0x32260 or 0x32d74 and memory RVA 0x42474.'
        }
    } elseif ($Module -ne 'Effect.dll' -or $code -notin 0x14090, 0x14816, 0xe9c0, 0xecc0, 0xecf0 -or
        $data -ne 0x255d4) {
        throw 'effectsettings requires an Effect.dll settings entry and memory RVA 0x255d4.'
    }
}
if ($Abi -in 'joyrange', 'joypeek') {
    $expectedEntry = if ($Abi -eq 'joyrange') { '1ad0' } else { '1b90' }
    if ($Module -ne 'Joystick.dll' -or [Convert]::ToInt32($Entry, 16) -ne [Convert]::ToInt32($expectedEntry, 16) -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x6360) {
        throw "$Abi requires Joystick.dll RVA 0x$expectedEntry and memory RVA 0x6360."
    }
}

$manifest = Join-Path $PSScriptRoot '../../docs/reference/original-binaries.md'
function Get-VerifiedImagePath([string]$Module) {
    $pattern = '^\s*\|\s*`' + [regex]::Escape($Module) + '`\s*\|\s*\d+\s*\|\s*`([a-fA-F0-9]{64})`\s*\|\s*$'
    $hashes = @(foreach ($line in (Get-Content -LiteralPath $manifest -Encoding UTF8)) {
        $match = [regex]::Match($line, $pattern)
        if ($match.Success) {
            $match.Groups[1].Value
        }
    })
    if ($hashes.Count -ne 1) {
        throw "Expected one GOG SHA-256 for $Module in $manifest. Found $($hashes.Count)."
    }

    $path = [IO.Path]::GetFullPath([IO.Path]::Combine($GogRoot, $Module))
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        $actualHash = [BitConverter]::ToString($sha.ComputeHash([IO.File]::ReadAllBytes($path))).Replace('-', '')
    } finally {
        $sha.Dispose()
    }
    if ($actualHash -ne $hashes[0]) {
        throw "SHA-256 mismatch for ${Module}. Expected $($hashes[0]), found $actualHash."
    }
    return $path
}

$path = Get-VerifiedImagePath $Module
$dependency = ''
if ($Abi -in 'pointpoly', 'anitriangle') {
    $code = [Convert]::ToInt32($Entry, 16)
    $data = [Convert]::ToInt32($MemoryRva, 16)
    if ($Module -eq 'AniMesh.dll' -and $data -eq 0x200e4 -and
        (($Abi -eq 'pointpoly' -and $code -eq 0x19324) -or ($Abi -eq 'anitriangle' -and $code -eq 0x11090))) {
        $dependency = Get-VerifiedImagePath 'Ngi32.dll'
    } elseif ($Module -ne 'Ngi32.dll' -or $Abi -ne 'pointpoly' -or $code -ne 0x1e60 -or $data -ne 0) {
        throw 'Expected Ngi32.dll 0x1e60 or AniMesh.dll 0x19324/0x11090 with imports at 0x200e4.'
    }
}

$helperPath = ''
if ($Abi -eq 'ngibits') {
    if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x1b6b0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'ngibits requires Ngi32.dll RVA 0x1b6b0 and no global memory.'
    }
} elseif ($Abi -eq 'ngidispatch') {
    if ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x2f90, 0x4470, 0x44c0, 0x4510, 0x4560, 0x45f0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a058) {
        throw 'ngidispatch requires the Ngi32.dll dispatch initializer or a table export and globals at 0x3a058.'
    }
} elseif ($Abi -eq 'btoken') {
    if ($Module -ne 'Behavior.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x48240 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'btoken requires Behavior.dll RVA 0x48240 and no global memory.'
    }
} elseif ($Abi -eq 'uirect') {
    if ($Module -ne 'iron3d.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x35d50 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'uirect requires iron3d.dll RVA 0x35d50 and no global memory.'
    }
} elseif ($Abi -eq 'aiproblem') {
    if ($Module -ne 'ai.dll' -or [Convert]::ToInt32($MemoryRva, 16) -ne 0 -or
        [Convert]::ToInt32($Entry, 16) -notin 0x2970, 0x4330, 0x4380, 0x43a0, 0x43c0, 0x4420, 0x4460,
            0x4490, 0x44b0, 0x4510, 0x4520, 0x4790, 0x4e50, 0x6c80, 0x6cd0, 0x6d60) {
        throw 'aiproblem requires a known ai.dll problem or condition method and no global memory.'
    }
} elseif ($Abi -eq 'aistatus') {
    if ($Module -ne 'ai.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0xe430 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'aistatus requires ai.dll RVA 0xe430 and no global memory.'
    }
} elseif ($Abi -in 'rngseed', 'rngspan') {
    $code = [Convert]::ToInt32($Entry, 16)
    $data = [Convert]::ToInt32($MemoryRva, 16)
    $terrain = $Module -eq 'Terrain.dll' -and $data -eq 0x6eae0
    $behavior = $Module -eq 'Behavior.dll' -and $data -eq 0x63c1c
    $iron = $Module -eq 'iron3d.dll' -and $data -eq 0x105750
    if ($Abi -eq 'rngseed') {
        if (!(($terrain -and $code -eq 0x58845) -or ($iron -and $code -eq 0xb47a6))) {
            throw 'rngseed requires Terrain.dll 0x58845/0x6eae0 or iron3d.dll 0xb47a6/0x105750.'
        }
    } elseif (!(($terrain -and $code -eq 0x5884f) -or ($behavior -and $code -eq 0x4ce3c) -or ($iron -and $code -eq 0xb47b0))) {
        throw 'rngspan requires Terrain.dll 0x5884f/0x6eae0, Behavior.dll 0x4ce3c/0x63c1c or iron3d.dll 0xb47b0/0x105750.'
    }
} elseif ($Abi -eq 'trfrow') {
    if ($Module -ne 'MisLoad.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x2aa0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'trfrow requires MisLoad.dll RVA 0x2aa0 and no global memory.'
    }
} elseif ($Abi -eq 'trfgroups') {
    if ($Module -ne 'MisLoad.dll' -or [Convert]::ToInt32($Entry, 16) -notin 0x2cf0, 0x2d20 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw 'trfgroups requires MisLoad.dll RVA 0x2cf0 or 0x2d20 and no global memory.'
    }
} elseif ($Abi -in 'anislot', 'anistage') {
    $expected = if ($Abi -eq 'anislot') { 0x124d0 } else { 0x5810 }
    if ($Module -ne 'AniMesh.dll' -or [Convert]::ToInt32($Entry, 16) -ne $expected -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw ('{0} requires AniMesh.dll RVA 0x{1:x} and no global memory.' -f $Abi, $expected)
    }
} elseif ($Abi -eq 'objectkind') {
    $vtable = [Convert]::ToInt32($MemoryRva, 16)
    $expected = switch ($Module) {
        'Terrain.dll' { @{0x64474=0x13520; 0x6551c=0x33ae0; 0x65a08=0x41e00; 0x66558=0x4fb10}[$vtable] }
        'MisLoad.dll' { if ($vtable -eq 0xe130) { 0x2810 } }
        'AniMesh.dll' { if ($vtable -eq 0x201d4) { 0x2fd0 } }
    }
    if (!$expected -or [Convert]::ToInt32($Entry, 16) -ne $expected) {
        throw 'objectkind requires a known object vtable and its method at +0x2c.'
    }
} elseif ($Abi -eq 'worldinput') {
    $expected = @{0x145a0=0x2a490; 0x145c0=0x234fc; 0x145d0=0x234fc; 0x14760=0x7951d4}[[Convert]::ToInt32($Entry, 16)]
    if ($Module -ne 'World3D.dll' -or !$expected -or [Convert]::ToInt32($MemoryRva, 16) -ne $expected) {
        throw 'worldinput requires a known World3D.dll keyboard or mouse entry and its global memory.'
    }
} elseif ($Abi -eq 'worldregistry') {
    if ($Module -ne 'World3D.dll' -or [Convert]::ToInt32($Entry, 16) -notin 0x7820, 0x7860, 0x78e0, 0x7920, 0x7990 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x13d520) {
        throw 'worldregistry requires World3D.dll RVA 0x7820, 0x7860, 0x78e0, 0x7920 or 0x7990 and memory RVA 0x13d520.'
    }
} elseif ($Abi) {
    if ($Abi -in 'allmul', 'allshl', 'exp2stack', 'expfraction', 'expzero', 'crtmemcmp', 'crtstrcmp', 'crtstrncmp') {
        $allowed = switch ($Abi) {
            'crtmemcmp' { @{
                'services.dll' = 0x30a30; 'iron3d.dll' = 0xb5af0
            } }
            'crtstrcmp' { @{
                'ai.dll' = 0x22150; 'ArealMap.dll' = 0x2fa60; 'Behavior.dll' = 0x4e4a0
                'iron3d.dll' = 0xb8d60; 'MisLoad.dll' = 0xafa0; 'services.dll' = 0x14100
                'Terrain.dll' = 0x5a980; 'Wizard.dll' = 0x54f0; 'World3D.dll' = 0x1d8e0
            } }
            'crtstrncmp' { @{
                'ai.dll' = 0x2fda0; 'AniMesh.dll' = 0x1dbb0; 'ArealMap.dll' = 0x357d0
                'Behavior.dll' = 0x54620; 'Control.dll' = 0x38ea0; 'Effect.dll' = 0x1b510
                'iron3d.dll' = 0xbd0b0; 'Net.dll' = 0xc5e0; 'Ngi32.dll' = 0x2eb80
                'services.dll' = 0x17330; 'Terrain.dll' = 0x5ffe0; 'Wizard.dll' = 0x9980
                'World3D.dll' = 0x1e450
            } }
            'allmul' { @{
                'ai.dll' = 0x2b370; 'ArealMap.dll' = 0x30e90; 'Behavior.dll' = 0x4efe0
                'iron3d.dll' = 0xb8f90; 'services.dll' = 0x13e40; 'Terrain.dll' = 0x5e840
                'Wizard.dll' = 0x9f50; 'World3D.dll' = 0x1c970
            } }
            'allshl' { @{
                'ai.dll' = 0x32c20; 'ArealMap.dll' = 0x35fc0; 'Behavior.dll' = 0x564f0
                'Terrain.dll' = 0x603c0; 'Wizard.dll' = 0x9f90; 'World3D.dll' = 0x1e6a0
            } }
            'expfraction' { @{
                'ai.dll' = 0x2b63e; 'Behavior.dll' = 0x519ee; 'Control.dll' = 0x3506e; 'Effect.dll' = 0x1613e
            } }
            'expzero' { @{
                'ai.dll' = 0x23b56; 'Behavior.dll' = 0x506d6; 'Control.dll' = 0x343b6; 'Effect.dll' = 0x162f6
            } }
            'exp2stack' { @{
                'ai.dll' = 0x23c80; 'ArealMap.dll' = 0x30b80; 'Behavior.dll' = 0x50800
                'Control.dll' = 0x344e0; 'Effect.dll' = 0x16420; 'iron3d.dll' = 0xbba30
                'Ngi32.dll' = 0x2ce60; 'Terrain.dll' = 0x5efb0; 'Wizard.dll' = 0x6130
            } }
        }
        if ($allowed[$Module] -ne [Convert]::ToInt32($Entry, 16) -or [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
            throw "Expected a GOG $Abi entry and no global memory."
        }
    }
    if ($Abi -in 'divcore', 'divpair', 'divsave', 'divswitch', 'divmemory', 'remcore', 'rempair', 'rementry') {
        $core = @{ 'ai.dll' = 0x31af0; 'Behavior.dll' = 0x55340; 'Control.dll' = 0x37d10; 'Effect.dll' = 0x19ab0 }[$Module]
        $offsets = @{
            divcore = @(0)
            divpair = @(0x5b6, 0x5c9)
            divsave = @(0x7dc, 0x7f1)
            divswitch = @(0x117)
            divmemory = @(0x5dc, 0x628, 0x674, 0x6a8, 0x6dc, 0x728, 0x774, 0x7a8)
            remcore = @(0x806, 0xabe)
            rempair = @(0xa0c, 0xcc4)
            rementry = @(0xd79, 0xd7f, 0xd85, 0xd88)
        }[$Abi]
        if (!$core -or ([Convert]::ToInt32($Entry, 16) - $core) -notin $offsets -or [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
            throw "Expected a GOG $Abi entry and no global memory."
        }
    }
    if ($Abi -eq 'ngidraw' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x75e0, 0x8680, 0x86e0, 0x8700, 0x8750, 0x8bf0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a464)) {
        throw 'ngidraw requires Ngi32.dll RVA 0x75e0, 0x8680, 0x86e0, 0x8700, 0x8750 or 0x8bf0 and memory RVA 0x3a464.'
    }
    if ($Abi -eq 'ngiproject') {
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin 0x8660, 0x10820, 0x1d980, 0x1d9a0, 0x1dac0 -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a0b4) {
            throw 'Expected an Ngi32.dll projection or vector entry and the matrix product slot.'
        }
    }
    if ($Abi -eq 'ngifast') {
        $methods = @(0x14330, 0x15d80, 0x17d70, 0x1c540, 0x1c620, 0x1ca00, 0x1cad0, 0x1cd70, 0x1cf50, 0x1d280, 0x1d6f0, 0x1d830, 0x1d8f0,
            0x1dbf0, 0x1dc70, 0x1df50, 0x1dff0, 0x1e5d0, 0x23fc0, 0x240a0)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3722c) {
            throw 'Expected an Ngi32.dll matrix or g_FastProc entry and the length cell RVA 0x3722c.'
        }
    }
    if ($Abi -eq 'ngirender') {
        $methods = @(0x7db0, 0x7020, 0x73f0, 0x7ca0, 0x6d00, 0x6f70, 0x6fc0, 0x7d40, 0x7d60, 0x8aa0, 0x6e50, 0x6e80,
            0x7fb0, 0x54b0, 0x8090, 0x8940, 0x8a70, 0x8ad0, 0x8ae0, 0x8b20, 0x8b50, 0x8b80, 0x8bb0, 0x8bd0)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a464) {
            throw 'Expected an Ngi32.dll renderer method or 0x54b0 and the HRESULT slot RVA 0x3a464.'
        }
    }
    if ($Abi -eq 'ngistartup') {
        $methods = @(0x15a90, 0x4bd0, 0x5030, 0x5040, 0x51d0, 0x5280, 0x4a80, 0x5410, 0x5460, 0x55e0, 0x5640,
            0x8fa0, 0x9130, 0x66c0, 0x6880)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a460) {
            throw 'Expected an Ngi32.dll startup-path function and the renderer singleton RVA 0x3a460.'
        }
    }
    if ($Abi -eq 'ngiconstruct') {
        $methods = @(0x2b70, 0x2a10, 0x2b50, 0x4b60, 0x4c70, 0x5660, 0x5e10, 0x6620, 0x8c50, 0x8e70, 0x9010,
            0x6940, 0x6be0, 0x7d80, 0x6580, 0x9160, 0xf730, 0xf800, 0xf8c0, 0x113a0, 0x11410, 0x11430, 0x114a0,
            0x114e0, 0x19e80, 0x7f50, 0xf620, 0xf9b0, 0xfb30, 0xf3d0, 0xf480, 0x10310, 0xf510, 0xf460, 0x103b0,
            0x10120, 0x7e10, 0x7e50, 0x7170, 0x9500, 0x7c00, 0x11500, 0x11680, 0x11550, 0x115c0, 0x11600, 0x11630,
            0x11640, 0x11660, 0x7470, 0x7dd0, 0x10c10, 0x10cc0, 0x10d80, 0x11a70, 0x11a80, 0x11d80, 0x12060, 0x120f0,
            0x11e60, 0x11f50, 0x11f80, 0x11f20, 0x11fc0, 0x119f0, 0x11700, 0x11800, 0x118d0, 0x11770, 0xdac0, 0x117e0,
            0x11750)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a058) {
            throw 'Expected an Ngi32.dll renderer creation, release, pixel copier, palette, texture, view, vertex buffer, draw, font or resource file function and the dispatch table RVA 0x3a058.'
        }
    }
    if ($Abi -eq 'ngitexel') {
        $methods = @(0x5900, 0x5930, 0x5a40, 0x5a70, 0x5b70, 0x5ba0, 0x5c90, 0x5cc0, 0x5db0, 0x5de0)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x34478) {
            throw 'Expected an Ngi32.dll texel converter and the texture-format table RVA 0x34478.'
        }
    }
    if ($Abi -eq 'ngirows') {
        $methods = @(0x1d640, 0x24bb0, 0x103f0, 0x10740, 0x107b0, 0x10a40, 0x10ae0, 0x10b30, 0x10b80, 0x25d70)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a19c) {
            throw 'Expected an Ngi32.dll scanline entry and the MMX finish slot.'
        }
    }
    if ($Abi -eq 'ngitexture') {
        $methods = @(0xf580, 0xff60, 0x10090, 0x100f0, 0x10100, 0x10120, 0x10140, 0x10180, 0x10190,
            0x101a0, 0x101c0, 0x101d0, 0x101f0, 0x10290, 0x10bf0)
        if ($Module -ne 'Ngi32.dll' -or [Convert]::ToInt32($Entry, 16) -notin $methods -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x31110) {
            throw 'Expected an Ngi32.dll texture method and its HeapAlloc import.'
        }
    }
    if ($Abi -eq 'ngireturn') {
        $rva = [Convert]::ToInt32($Entry, 16)
        $group = $rva -ge 0x2590 -and $rva -le 0x2660 -and ($rva -band 15) -eq 0
        $otherReturns = @(0x23d0, 0x2990, 0x2a00, 0x47d0, 0x8300, 0xd290, 0xf210, 0x12910,
            0x15850, 0x169e0, 0x19260, 0x20120, 0x208d0, 0x2a52b, 0x2f221, 0x2f381, 0x2f435, 0x30381)
        if ($Module -ne 'Ngi32.dll' -or (!$group -and $rva -notin $otherReturns) -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
            throw 'Expected an Ngi32.dll return entry with no globals.'
        }
    }
    if ($Abi -in 'op9cap', 'op9quad', 'op9init') {
        $op9Entry = @{ op9cap = 0x18190; op9quad = 0x18310; op9init = 0x18520 }[$Abi]
        if ($Module -ne 'Terrain.dll' -or [Convert]::ToInt32($Entry, 16) -ne $op9Entry -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x64090) {
            throw 'Expected the matching Terrain.dll entry and HeapAlloc import.'
        }
    }
    $mathEntry = @{
        aifload = 0x23cc5; aifclass = 0x23d08; aicw = 0x23c95
        airestore = 0x23d1e; ainancode = 0x23cac; aiparity = 0x21225
    }[$Abi]
    if ($mathEntry -and ($Module -ne 'ai.dll' -or [Convert]::ToInt32($Entry, 16) -ne $mathEntry -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
        throw 'Expected the matching ai.dll x87 entry with no global memory.'
    }
    if ($Abi -eq 'cxxthrow') {
        $expected = @{
            'ai.dll' = @(0x1da10, 0x34058)
            'ArealMap.dll' = @(0x2e20a, 0x3904c)
            'Behavior.dll' = @(0x4c6e8, 0x59060)
            'iron3d.dll' = @(0xb442d, 0xe40a4)
            'MisLoad.dll' = @(0x7d5b, 0xe030)
            'services.dll' = @(0x12b23, 0x3a080)
            'Terrain.dll' = @(0x58327, 0x6408c)
            'Wizard.dll' = @(0x45c4, 0xc00c)
        }[$Module]
        if (!$expected -or [Convert]::ToInt32($Entry, 16) -ne $expected[0] -or
            [Convert]::ToInt32($MemoryRva, 16) -ne $expected[1]) {
            throw 'cxxthrow requires a GOG CxxThrowException entry and its RaiseException import.'
        }
    }
    if ($Abi -eq 'calendar' -and ($Module -ne 'Terrain.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x50da0, 0x50e40 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
        throw 'calendar requires a Terrain.dll calendar helper and no global memory.'
    }
    if ($Abi -eq 'bunary') {
        $rva = [Convert]::ToInt32($Entry, 16)
        $operator = $Module -eq 'Behavior.dll' -and $rva -in 0x483a0, 0x48400, 0x48430, 0x48460, 0x48490, 0x484d0, 0x484f0
        if ([Convert]::ToInt32($MemoryRva, 16) -ne 0 -or
            !($operator -or ($Module -eq 'ArealMap.dll' -and $rva -eq 0x1ba60))) {
            throw 'bunary requires a known RET 4 function returning ST(0) and no global memory.'
        }
    }
    if ($Abi -eq 'bcurve') {
        if ($Module -ne 'Behavior.dll' -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x590fc -or
                [Convert]::ToInt32($Entry, 16) -notin 0x1f150, 0x1f5b0, 0x1f660, 0x1f680, 0x1f700,
                    0x1f780, 0x1f8a0, 0x20f70, 0x21070) {
            throw 'Expected a GOG Behavior curve or vector entry and g_FastProc import.'
        }
        $dependency = Get-VerifiedImagePath 'Ngi32.dll'
    }
    if ($Abi -eq 'normal') {
        $code = [Convert]::ToInt32($Entry, 16)
        $data = [Convert]::ToInt32($MemoryRva, 16)
        if (($Module -eq 'ArealMap.dll' -and $data -eq 0x390e8 -and $code -in 0x17760, 0x177d0, 0x17840, 0x178a0) -or
            ($Module -eq 'Terrain.dll' -and $data -eq 0x640f8 -and $code -eq 0x246a0)) {
            $dependency = Get-VerifiedImagePath 'Ngi32.dll'
        } elseif ($Module -ne 'Ngi32.dll' -or $data -ne 0x3a058 -or
                $code -notin 0x24660, 0x1d6d0, 0x1d690, 0x246b0, 0x1fdd0, 0x1d7b0, 0x1d7f0) {
            throw 'Expected a GOG ArealMap normalizer, Terrain packet distance or Ngi32 x87/SSE target.'
        }
    }
    if ($Abi -eq 'pointprojection') {
        $code = [Convert]::ToInt32($Entry, 16)
        $data = [Convert]::ToInt32($MemoryRva, 16)
        if (($Module -eq 'Terrain.dll' -and $code -eq 0x55e80 -and $data -eq 0x640f8) -or
            ($Module -eq 'Behavior.dll' -and $code -eq 0x433d0 -and $data -eq 0x590fc) -or
            ($Module -eq 'iron3d.dll' -and $code -eq 0xcd150 -and $data -eq 0xe4180)) {
            $dependency = Get-VerifiedImagePath 'Ngi32.dll'
        } elseif ($Module -ne 'Ngi32.dll' -or $data -ne 0x3a058 -or $code -notin 0x24180, 0x1f850, 0x1d090, 0x1cef0) {
            throw 'Expected a camera projection with its g_FastProc import or an x87/SSE Ngi32.dll target.'
        }
    }
    if ($Abi -eq 'sunparams' -and ($Module -ne 'Terrain.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x4b680, 0x4bd20, 0x4b6b0, 0x43790, 0xfe20, 0x41860, 0x45b70, 0x437a0, 0x437b0, 0x437c0, 0x41850 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x660e0)) {
        throw 'sunparams requires a Terrain.dll sun interface method and vtable at 0x660e0.'
    }
    if ($Abi -eq 'terrainsettings' -and ($Module -ne 'Terrain.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x37f60, 0x382d0, 0x38320, 0x383e0, 0x38620, 0x38640, 0x38670, 0x38690, 0x386b0, 0x386e0, 0x38700, 0x38890, 0x38960, 0x38970, 0x54848, 0x54872, 0x54890, 0x55270 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x72720)) {
        throw 'terrainsettings requires a Terrain.dll settings method and descriptors at 0x72720.'
    }
    if ($Abi -eq 'aicondition' -and ($Module -ne 'ai.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x93aa, 0x94f1 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x550b4)) {
        throw 'aicondition requires ai.dll handler 20 or 27 and the condition cursor at 0x550b4.'
    }
    if ($Abi -eq 'tfnt' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x10cc0, 0x10d50, 0x10d60, 0x10db0, 0x10dd0, 0x10de0, 0x11320, 0x11380 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x31858)) {
        throw 'tfnt requires a supported Ngi32.dll font method and vtable RVA 0x31858.'
    }
    if ($Abi -eq 'lzss' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -ne 0x1b22e -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x3a910)) {
        throw 'lzss requires Ngi32.dll RVA 0x1b22e and window RVA 0x3a910.'
    }
    if ($Abi -eq 'lzhtree' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x1afe0, 0x1b0ae -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x3b94c)) {
        throw 'lzhtree requires Ngi32.dll RVA 0x1afe0 or 0x1b0ae and table RVA 0x3b94c.'
    }
    if ($Abi -eq 'unitcost') {
        $expected = @{'iron3d.dll'=0x56f50; 'Behavior.dll'=0x29810; 'World3D.dll'=0x153a0}[$Module]
        if (!$expected -or [Convert]::ToInt32($Entry, 16) -ne $expected -or [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
            throw 'unitcost requires iron3d.dll 0x56f50, Behavior.dll 0x29810 or World3D.dll 0x153a0 and no global memory.'
        }
    }
    if ($Abi -eq 'variation' -and ($Module -ne 'iron3d.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x8eb10, 0x8ecc0 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0xe6164)) {
        throw 'variation requires iron3d.dll RVA 0x8eb10 or 0x8ecc0 and vtable RVA 0xe6164.'
    }
    if ($Abi -eq 'ngimatrix' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x7030, 0x9450 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x31684)) {
        throw 'ngimatrix requires Ngi32.dll RVA 0x7030 or 0x9450 and constant 1.0 at 0x31684.'
    }
    if ($Abi -eq 'missionresult' -and ($Module -ne 'iron3d.dll' -or
        [Convert]::ToInt32($Entry, 16) -ne 0x611d0 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0xe42cc)) {
        throw 'missionresult requires iron3d.dll RVA 0x611d0 and sound import RVA 0xe42cc.'
    }
    if ($Abi -eq 'segmentplane' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -ne 0x1d560 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0x37224)) {
        throw 'segmentplane requires Ngi32.dll RVA 0x1d560 and threshold at 0x37224.'
    }
    if ($Abi -in 'anivector', 'aniscale', 'aniplane') {
        $expected = @{anivector=0xee40; aniscale=0xe3b0; aniplane=0xf260}[$Abi]
        if ($Module -ne 'AniMesh.dll' -or [Convert]::ToInt32($Entry, 16) -ne $expected -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
            throw ('{0} requires AniMesh.dll RVA 0x{1:x} and no global memory.' -f $Abi, $expected)
        }
    }
    if ($Abi -eq 'fxrng') {
        $code = [Convert]::ToInt32($Entry, 16)
        $data = [Convert]::ToInt32($MemoryRva, 16)
        if ($Module -ne 'Effect.dll' -or !(($code -eq 0x2220 -and $data -eq 0) -or
            ($code -eq 0x2680 -and $data -eq 0x23688))) {
            throw 'fxrng requires Effect.dll 0x2220/0 or 0x2680/0x23688.'
        }
    }
    if ($Abi -eq 'controlresource' -and ($Module -ne 'Control.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x21820, 0x21860, 0x21890, 0x21d00, 0x265c0, 0x2e540 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x3b18c)) {
        throw 'controlresource requires a Control.dll resource method and zero constant at RVA 0x3b18c.'
    }
    if ($Abi -eq 'bprofile') {
        $code = [Convert]::ToInt32($Entry, 16)
        $data = [Convert]::ToInt32($MemoryRva, 16)
        if ($Module -ne 'Behavior.dll' -or !(($code -eq 0x8a80 -and $data -eq 0) -or
            ($code -in 0x22d90, 0x22e20 -and $data -eq 0x591b0))) {
            throw 'bprofile requires the Behavior.dll class selector or a profile block method.'
        }
    }
    if ($Abi -eq 'exitlist') {
        $entries = switch ($Module) {
            'MisLoad.dll' { @(0x4a00, 0x4a20, 0x4a30, 0x5d00, 0x5d10, 0x5d30, 0x5d40,
                0x6630, 0x6640, 0x6660, 0x6670, 0x78d7, 0x7944) }
            'Wizard.dll' { @(0x13c0, 0x13d0, 0x13f0, 0x1400, 0x1410, 0x418b, 0x41f8) }
        }
        if (!$entries -or [Convert]::ToInt32($Entry, 16) -notin $entries -or
            [Convert]::ToInt32($MemoryRva, 16) -ne 0x1000) {
            throw 'exitlist requires a MisLoad.dll or Wizard.dll static object or exit list entry.'
        }
    }
    if ($Abi -eq 'bvalue' -and ($Module -ne 'Behavior.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x45e30, 0x466f0, 0x46760, 0x46890, 0x468e0, 0x46930 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x5d0e0)) {
        throw 'bvalue requires a Behavior.dll value reader and scratch RVA 0x5d0e0.'
    }
    if ($Abi -eq 'bstring' -and ($Module -ne 'Behavior.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x47430, 0x47440, 0x47450, 0x48ca0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x59030)) {
        throw 'bstring requires a Behavior.dll string assignment and HeapFree slot RVA 0x59030.'
    }
    if ($Abi -eq 'btimer' -and ($Module -ne 'Behavior.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x2ccb0, 0x4c4c0, 0x4c500, 0x4c540, 0x4c550 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x5d0e0)) {
        throw 'btimer requires a Behavior.dll timer method and scratch RVA 0x5d0e0.'
    }
    if ($Abi -eq 'camera' -and ($Module -ne 'Terrain.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x4f620, 0x4f640, 0x4f650, 0x4f680, 0x4f760, 0x4f770, 0x4f980, 0x4f9c0, 0x4fa20, 0x4fa60, 0x4fae0, 0x4fb00 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x665b4)) {
        throw 'camera requires a Terrain.dll camera method and vtable RVA 0x665b4.'
    }
    if ($Abi -eq 'rsli' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x19bc0, 0x19d60, 0x19db0, 0x19df0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x31154)) {
        throw 'rsli requires an Ngi32.dll directory export and the wsprintfA slot at 0x31154.'
    }
    if ($Abi -eq 'nres' -and ($Module -ne 'Ngi32.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x19df0, 0xdf80, 0x11e60, 0x11f20, 0x11f50, 0x11f80, 0x11fc0, 0x197d0,
            0x12690, 0x126a0, 0x126b0, 0x126d0, 0x126e0, 0x12700, 0x12730, 0x12760, 0x12790, 0x127b0 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x318bc)) {
        throw 'nres requires an Ngi32.dll resource method and vtable RVA 0x318bc.'
    }
    if ($Abi -eq 'commandlink') {
        $code = [Convert]::ToInt32($Entry, 16)
        $data = [Convert]::ToInt32($MemoryRva, 16)
        if (!(($Module -eq 'iron3d.dll' -and $code -in 0x77260, 0x77290, 0x773a0 -and $data -eq 0xe64d0) -or
            ($Module -eq 'iron3d.dll' -and $code -eq 0x7eda0 -and $data -eq 0xe4374) -or
            ($Module -eq 'Control.dll' -and $code -in 0x2e580, 0x2ed60 -and $data -eq 0x48a30))) {
            throw 'commandlink requires an iron3d.dll unit query or a Control.dll device query.'
        }
    }
    if ($Abi -eq 'satellite' -and ($Module -ne 'iron3d.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x395b0, 0x395d0, 0x395f0, 0x39610, 0x39620, 0x658a0, 0x745f0, 0x9f460 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x10a5f8)) {
        throw 'satellite requires an iron3d.dll contact method and game pointer at 0x10a5f8.'
    }
    if ($Abi -eq 'material' -and ($Module -ne 'World3D.dll' -or
        [Convert]::ToInt32($Entry, 16) -ne 0x3030 -or [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
        throw 'material requires World3D.dll RVA 0x3030 and no global memory.'
    }
    if ($Abi -eq 'polygon' -and ($Module -ne 'ArealMap.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x17b90)) {
        throw 'polygon requires ArealMap.dll RVA 0x17b90.'
    }
    if ($Abi -eq 'vertices' -and ($Module -ne 'ArealMap.dll' -or [Convert]::ToInt32($Entry, 16) -ne 0x18090)) {
        throw 'vertices requires ArealMap.dll RVA 0x18090.'
    }
    if ($Abi -eq 'worldclock' -and ($Module -ne 'World3D.dll' -or
        [Convert]::ToInt32($Entry, 16) -notin 0x5140, 0x5160, 0x5190 -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0x2a470)) {
        throw 'worldclock requires World3D.dll RVA 0x5140, 0x5160 or 0x5190 and memory RVA 0x2a470.'
    }
    $helperPath = [IO.Path]::GetFullPath((Join-Path $PSScriptRoot '../../target/oracle/x87.dll'))
    if (!(Test-Path -LiteralPath $helperPath -PathType Leaf)) {
        throw "Missing $helperPath. Run tools/oracle/build-x87.ps1."
    }
}
if ($Abi -eq 'controlcameramotion' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x23ab0 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
    throw 'controlcameramotion requires Control.dll RVA 0x23ab0 and no global memory.'
}
if ($Abi -eq 'controltimeline' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x21a30 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
    throw 'controltimeline requires Control.dll RVA 0x21a30 and no global memory.'
}
if ($Abi -eq 'controltimelineinverse' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x221b0 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
    throw 'controltimelineinverse requires Control.dll RVA 0x221b0 and no global memory.'
}
if ($Abi -in 'controltimelineinit', 'controltimelinetarget') {
    $expected = if ($Abi -eq 'controltimelineinit') { 0x219b0 } else { 0x2b370 }
    if ($Module -ne 'Control.dll' -or [Convert]::ToInt32($Entry, 16) -ne $expected -or
        [Convert]::ToInt32($MemoryRva, 16) -ne 0) {
        throw "$Abi requires Control.dll RVA 0x$('{0:x}' -f $expected) and no global memory."
    }
}
if ($Abi -eq 'controltimelinedeadline' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x22120 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0)) {
    throw 'controltimelinedeadline requires Control.dll RVA 0x22120 and no global memory.'
}
if ($Abi -eq 'controlglobals' -and ($Module -ne 'Control.dll' -or
    [Convert]::ToInt32($Entry, 16) -ne 0x6350 -or
    [Convert]::ToInt32($MemoryRva, 16) -ne 0x42478)) {
    throw 'controlglobals requires Control.dll RVA 0x6350 and memory RVA 0x42478.'
}

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.Runtime.InteropServices;

public static class FparkanOriginalOracle
{
    private const uint DontResolveDllReferences = 1;
    private const uint SearchDllLoadDir = 0x100;
    private const uint SearchSystem32 = 0x800;

    // Keep the values in sync with InvokeX87 in x87.cpp.
    private enum X87Abi : uint {
        sincos, ftol, round, uintpair, global, angles, dimensions, polygon, vertices, allmul, allshl, exp2stack,
        worldclock, joyrange, joypeek,
        launcher, controlsettings, effectsettings, netdialog, fxepoch, fxrestart, controldevices,
        frnd, controlword, material, satellite, commandlink, nres, rsli, camera, btimer, bprofile, controlresource, fxrng,
        segmentplane, anivector, aniscale, aniplane, pointpoly, anitriangle, missionresult, ngimatrix, variation, unitcost, lzhtree, lzss, tfnt, aicondition, terrainsettings, sunparams, pointprojection,
        crtmemcmp, crtstrcmp, crtstrncmp, normal, bcurve, bunary, cxxthrow, calendar,
        aifload, aifclass, aicw, airestore, ainancode, aiparity, bstring, bvalue, exitlist, expfraction, expzero,
        divcore, divpair, divsave, divswitch, divmemory, remcore, rempair, rementry,
        op9cap, op9quad, op9init, ngireturn, ngitexture, ngirows, ngiproject, ngidraw, netquery, joyquery, joydevice, ngifast, ngirender, ngitexel, ngistartup, ngiconstruct, controlcameramotion, controltimeline, controltimelineinverse, controltimelineinit, controltimelinetarget, controltimelinedeadline
    }

    private enum X87Status : uint {
        Success, InvalidAbi, InvalidPacket, InvalidMemory, ChangedControlWord,
        InvalidEntry, ImportProtectionChangeFailed, ImportProtectionRestoreFailed,
        ChangedJoystickGlobals, InvalidJoystickCall, InvalidLauncherCall, InvalidSettingsCall, InvalidNetDialogCall
    }

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr LoadLibraryExW(string fileName, IntPtr reserved, uint flags);

    [DllImport("kernel32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool FreeLibrary(IntPtr module);

    [DllImport("kernel32.dll", CharSet = CharSet.Ansi, ExactSpelling = true, SetLastError = true)]
    private static extern IntPtr GetProcAddress(IntPtr module, string name);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint OriginalEntry();

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate void ControlGlobalsEntry();

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint UnaryEntry(uint argument);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint TokenEntry(IntPtr source, IntPtr destination, out IntPtr next);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate uint SeedEntry(uint seed);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint TrfGroupEntry(IntPtr context, int index, IntPtr count);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate byte TrfRowEntry(IntPtr context, int index, IntPtr output);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate uint AniSlotEntry(IntPtr self, uint lod, int state);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint AniStageEntry(IntPtr self, uint node, uint stage);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate uint ObjectEntry(IntPtr self);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate uint RecordEntry(IntPtr self, IntPtr source);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate uint InitRecordEntry(IntPtr self, uint owner, uint id);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate uint ProblemEntry(IntPtr self, uint owner, uint kind, uint scalar,
        uint counter, uint step, uint first, uint second, uint third);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate void ClearEntry(IntPtr self);

    [UnmanagedFunctionPointer(CallingConvention.ThisCall)]
    private delegate byte UiRectEntry(IntPtr self, IntPtr x, IntPtr y);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint WorldRegistryPackEntry(IntPtr self, uint kind, uint subtype, uint group, uint index);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint WorldRegistryEntry(IntPtr self, uint id);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint WorldRegistrySetFlagsEntry(IntPtr self, uint id, uint flags);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint KeyEntry(uint index);

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate void LockEntry();

    [UnmanagedFunctionPointer(CallingConvention.StdCall)]
    private delegate uint MouseEntry(out int x, out int y, out int z);

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate X87Status X87Entry(X87Abi abi, IntPtr entry, IntPtr memory, int memoryCapacity,
        IntPtr packet, int packetLength, out uint result);

    public static int Run(string path, int entryRva, int memoryRva, string abi, string helperPath, string dependency)
    {
        // Read through EOF before writing results so the two process pipes cannot block each other.
        List<byte[]> inputs = ReadInputs();
        bool launcher = path.EndsWith(".exe", StringComparison.OrdinalIgnoreCase);
        if (launcher) {
            int size = entryRva == 0x1000 ? 352 : 300;
            foreach (byte[] input in inputs) {
                if (input.Length != size) {
                    throw new ArgumentException("Expected " + size + " bytes for iron_3d.exe.");
                }
            }
        }

        // The surface can free and replace its vertex buffer. Run the GOG
        // DLL's CRT initialization before using its own allocator.
        bool needsHeap = entryRva == 0x10820 && String.Equals(abi, "ngiproject", StringComparison.OrdinalIgnoreCase);
        IntPtr module = LoadLibraryExW(path, IntPtr.Zero,
            needsHeap ? SearchDllLoadDir | SearchSystem32 : DontResolveDllReferences);
        if (module == IntPtr.Zero) {
            throw new Win32Exception(Marshal.GetLastWin32Error(), "LoadLibraryExW failed for " + path);
        }

        IntPtr ngi = IntPtr.Zero;
        try {
            if (!String.IsNullOrEmpty(dependency)) {
                ngi = LoadLibraryExW(dependency, IntPtr.Zero, DontResolveDllReferences);
                if (ngi == IntPtr.Zero) {
                    throw new Win32Exception(Marshal.GetLastWin32Error(), "LoadLibraryExW failed for " + dependency);
                }
            }
            // The EXE has no relocations. Only this pre-call error permits a fresh process.
            if (launcher && module.ToInt32() != 0x400000) {
                Console.Error.WriteLine("iron_3d.exe requires base 0x00400000, got 0x{0:x8}.", module.ToInt32());
                return 487; // ERROR_INVALID_ADDRESS
            }
            int peHeader = Marshal.ReadInt32(module, 0x3c);
            int imageSize = Marshal.ReadInt32(module, peHeader + 0x50);
            if (entryRva <= 0 || entryRva >= imageSize || memoryRva < 0
                || memoryRva >= imageSize) {
                throw new ArgumentOutOfRangeException("RVA", "Entry or memory falls outside the PE image.");
            }
            IntPtr entry = IntPtr.Add(module, entryRva);
            IntPtr memory = IntPtr.Add(module, memoryRva);
            int memoryCapacity = imageSize - memoryRva;
            if (String.Equals(abi, "controlglobals", StringComparison.OrdinalIgnoreCase)) {
                var original = (ControlGlobalsEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ControlGlobalsEntry));
                RunControlGlobals(original, module, memory, inputs);
            } else if (abi.Length == 0) {
                var original = (OriginalEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(OriginalEntry));
                RunVectors(original, memory, memoryCapacity, inputs);
            } else if (String.Equals(abi, "ngibits", StringComparison.OrdinalIgnoreCase)) {
                var original = (UnaryEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(UnaryEntry));
                foreach (byte[] input in inputs) {
                    if (input.Length != 4) throw new FormatException("Expected one DWORD.");
                    WriteResult(original(BitConverter.ToUInt32(input, 0)), input);
                }
            } else if (String.Equals(abi, "ngidispatch", StringComparison.OrdinalIgnoreCase)) {
                RunDispatch(module, entry, entryRva, memory, memoryCapacity, inputs);
            } else if (String.Equals(abi, "rngseed", StringComparison.OrdinalIgnoreCase)
                    || String.Equals(abi, "rngspan", StringComparison.OrdinalIgnoreCase)) {
                RunRng(entry, memory, String.Equals(abi, "rngseed", StringComparison.OrdinalIgnoreCase), inputs);
            } else if (String.Equals(abi, "trfrow", StringComparison.OrdinalIgnoreCase)) {
                var original = (TrfRowEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(TrfRowEntry));
                foreach (byte[] input in inputs) {
                    RunTrfRow(original, input);
                }
            } else if (String.Equals(abi, "trfgroups", StringComparison.OrdinalIgnoreCase)) {
                var original = (TrfGroupEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(TrfGroupEntry));
                foreach (byte[] input in inputs) {
                    RunTrfGroup(original, input);
                }
            } else if (String.Equals(abi, "anislot", StringComparison.OrdinalIgnoreCase)) {
                var original = (AniSlotEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(AniSlotEntry));
                foreach (byte[] input in inputs) {
                    RunAniSlot(original, input);
                }
            } else if (String.Equals(abi, "anistage", StringComparison.OrdinalIgnoreCase)) {
                var original = (AniStageEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(AniStageEntry));
                foreach (byte[] input in inputs) {
                    RunAniStage(original, input);
                }
            } else if (String.Equals(abi, "btoken", StringComparison.OrdinalIgnoreCase)) {
                var original = (TokenEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(TokenEntry));
                foreach (byte[] input in inputs) {
                    // Two equally sized buffers and the normalized cursor DWORD.
                    int size = (input.Length - 4) / 2;
                    if (size < 1 || input.Length != 2 * size + 4 || input[size - 1] != 0)
                        throw new FormatException("Expected a terminated expression, output and cursor.");
                    GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
                    try {
                        IntPtr source = pinned.AddrOfPinnedObject();
                        IntPtr next;
                        uint value = original(source, IntPtr.Add(source, size), out next);
                        Marshal.WriteInt32(source, 2 * size, unchecked(next.ToInt32() - source.ToInt32()));
                        WriteResult(value, input);
                    } finally {
                        pinned.Free();
                    }
                }
            } else if (String.Equals(abi, "uirect", StringComparison.OrdinalIgnoreCase)) {
                var original = (UiRectEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(UiRectEntry));
                foreach (byte[] input in inputs) {
                    if (input.Length != 0x24) throw new FormatException("Expected rectangle and two coordinates.");
                    GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
                    try {
                        IntPtr rect = pinned.AddrOfPinnedObject();
                        WriteResult(original(rect, IntPtr.Add(rect, 0x1c), IntPtr.Add(rect, 0x20)), input);
                    } finally {
                        pinned.Free();
                    }
                }
            } else if (String.Equals(abi, "aiproblem", StringComparison.OrdinalIgnoreCase)) {
                foreach (byte[] input in inputs) RunAiProblem(module, entry, entryRva, input);
            } else if (String.Equals(abi, "aistatus", StringComparison.OrdinalIgnoreCase)) {
                var original = (ObjectEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ObjectEntry));
                foreach (byte[] input in inputs) {
                    if (input.Length != 0x434) {
                        throw new FormatException("Expected 0x434 bytes for AI handler 56.");
                    }
                    GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
                    try {
                        uint result = original(pinned.AddrOfPinnedObject());
                        WriteResult(result, input);
                    } finally {
                        pinned.Free();
                    }
                }
            } else if (String.Equals(abi, "objectkind", StringComparison.OrdinalIgnoreCase)) {
                if (memoryCapacity < 0x30 || Marshal.ReadIntPtr(memory, 0x2c) != entry) {
                    throw new FormatException("Unexpected object type method at vtable +0x2c.");
                }
                var original = (ObjectEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ObjectEntry));
                foreach (byte[] input in inputs) {
                    RunObjectKind(original, memory, memoryRva, input);
                }
            } else if (String.Equals(abi, "worldinput", StringComparison.OrdinalIgnoreCase)) {
                RunWorldInput(entry, entryRva, memory, memoryCapacity, inputs);
            } else if (String.Equals(abi, "worldregistry", StringComparison.OrdinalIgnoreCase)) {
                RunWorldRegistry(entry, entryRva, memory, memoryRva, memoryCapacity, inputs);
            } else {
                if (memoryRva == 0) {
                    memory = IntPtr.Zero;
                    memoryCapacity = 0;
                }
                RunX87Vectors(helperPath, (X87Abi)Enum.Parse(typeof(X87Abi), abi, true),
                    entry, memory, memoryCapacity, inputs);
            }
            return 0;
        } finally {
            if (ngi != IntPtr.Zero) FreeLibrary(ngi);
            if (!FreeLibrary(module)) {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "FreeLibrary failed for " + path);
            }
        }
    }

    private static List<byte[]> ReadInputs()
    {
        var inputs = new List<byte[]>();
        string line;
        while ((line = Console.ReadLine()) != null) {
            if (line.Length % 2 != 0) {
                throw new FormatException("Input vectors must contain whole hexadecimal bytes.");
            }
            byte[] input = new byte[line.Length / 2];
            for (int i = 0; i < input.Length; i++) {
                input[i] = byte.Parse(line.Substring(i * 2, 2),
                    NumberStyles.AllowHexSpecifier, CultureInfo.InvariantCulture);
            }
            inputs.Add(input);
        }
        return inputs;
    }

    private static void RunControlGlobals(ControlGlobalsEntry entry, IntPtr module, IntPtr memory, List<byte[]> inputs)
    {
        const int size = 64;
        byte[] initial = new byte[size];
        Marshal.Copy(memory, initial, 0, size);
        foreach (byte[] input in inputs) {
            if (input.Length != size) throw new FormatException("Expected a 64-byte Control settings block.");
            try {
                Marshal.Copy(input, 0, memory, size);
                entry();
                if (Marshal.ReadInt32(memory) != IntPtr.Add(module, 0x3b418).ToInt32())
                    throw new InvalidOperationException("Unexpected Control settings table.");
                byte[] output = new byte[size];
                Marshal.Copy(memory, output, 0, size);
                Array.Copy(BitConverter.GetBytes(0x3b418), 0, output, 0, 4);
                WriteResult(0, output);
            } finally {
                Marshal.Copy(initial, 0, memory, size);
            }
        }
    }

    private static void RunVectors(OriginalEntry entry, IntPtr memory, int memoryCapacity, List<byte[]> inputs)
    {
        int memorySize = 0;
        foreach (byte[] input in inputs) {
            memorySize = Math.Max(memorySize, input.Length);
        }
        if (memorySize > memoryCapacity) {
            throw new ArgumentOutOfRangeException("RVA", "Memory falls outside the PE image.");
        }
        byte[] initial = new byte[memorySize];
        Marshal.Copy(memory, initial, 0, initial.Length);
        foreach (byte[] input in inputs) {
            try {
                Marshal.Copy(input, 0, memory, input.Length);
                uint result = entry();
                byte[] output = new byte[input.Length];
                Marshal.Copy(memory, output, 0, output.Length);
                WriteResult(result, output);
            } finally {
                Marshal.Copy(initial, 0, memory, initial.Length);
            }
        }
    }

    private static void RunAiProblem(IntPtr module, IntPtr entry, int rva, byte[] input)
    {
        // Arguments, one guard DWORD, the object and one more guard DWORD.
        bool record = rva >= 0x43c0 && rva <= 0x4520;
        bool dispatch = rva == 0x44b0 || rva == 0x4510 || rva == 0x4520;
        int size = record ? 0x20 : rva == 0x4330 ? 0x13c : rva == 0x4380 ? 0x104 : rva == 0x43a0 ? 0x1c :
            rva == 0x4e50 ? 0x64 : 0x14;
        int offset = record || rva == 0x4e50 ? 36 : 4;
        if (input.Length != offset + size + 4) throw new FormatException("Unexpected AI object size.");
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr self = IntPtr.Add(pinned.AddrOfPinnedObject(), offset);
            uint result;
            int delta = unchecked(module.ToInt32() - 0x10000000);
            if (dispatch) {
                if (Marshal.ReadInt32(self, 12) != 0x100343f8) throw new FormatException("Invalid list vtable.");
                Marshal.WriteInt32(self, 12, unchecked(0x100343f8 + delta));
            }
            if (rva == 0x4420 || rva == 0x4490 || rva == 0x44b0) {
                var method = (RecordEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(RecordEntry));
                result = method(self, pinned.AddrOfPinnedObject());
            } else if (rva == 0x4460) {
                var init = (InitRecordEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(InitRecordEntry));
                result = init(self, BitConverter.ToUInt32(input, 4), BitConverter.ToUInt32(input, 8));
            } else if (rva == 0x4e50) {
                var init = (ProblemEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ProblemEntry));
                result = init(self, BitConverter.ToUInt32(input, 0), BitConverter.ToUInt32(input, 4),
                    BitConverter.ToUInt32(input, 8), BitConverter.ToUInt32(input, 12),
                    BitConverter.ToUInt32(input, 16), BitConverter.ToUInt32(input, 20),
                    BitConverter.ToUInt32(input, 24), BitConverter.ToUInt32(input, 28));
            } else if (rva == 0x6d60 || rva == 0x4510 || rva == 0x4520) {
                var clear = (ClearEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ClearEntry));
                clear(self);
                result = 0;
            } else {
                var method = (ObjectEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(ObjectEntry));
                result = method(self);
            }
            if (rva != 0x2970 && rva != 0x4490 && rva != 0x6d60 && rva != 0x4510 && rva != 0x4520) {
                if (result != unchecked((uint)self.ToInt32())) throw new InvalidOperationException("Expected this.");
                result = (uint)offset;
            }
            if (record && rva != 0x4490) {
                if (!dispatch) Marshal.WriteInt32(self, 0, unchecked(Marshal.ReadInt32(self, 0) - delta));
                Marshal.WriteInt32(self, 12, unchecked(Marshal.ReadInt32(self, 12) - delta));
            } else if (rva == 0x4790 || rva == 0x4e50 || rva == 0x6c80 || rva == 0x6cd0) {
                foreach (int field in rva == 0x4e50 ? new int[] { 0x34, 0x4c } : new int[] { 0 })
                    Marshal.WriteInt32(self, field, unchecked(Marshal.ReadInt32(self, field) - delta));
            }
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    private static void RunDispatch(IntPtr module, IntPtr entry, int rva, IntPtr memory,
        int capacity, List<byte[]> inputs)
    {
        const int size = 0x314;
        if (capacity < size) throw new ArgumentOutOfRangeException("RVA");
        int offset = rva == 0x2f90 ? 0 : 4;
        uint delta = unchecked((uint)module.ToInt32() - 0x10000000u);
        var init = offset == 0 ? (OriginalEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(OriginalEntry)) : null;
        var proc = offset != 0 ? (UnaryEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(UnaryEntry)) : null;
        byte[] saved = new byte[size];
        Marshal.Copy(memory, saved, 0, size);
        try {
            foreach (byte[] input in inputs) {
                if (input.Length != offset + size) throw new FormatException("Expected Ngi32 dispatch globals.");
                uint arg = offset == 0 ? 0 : BitConverter.ToUInt32(input, 0);
                if (rva == 0x45f0 && unchecked(arg * 4) >= size) throw new ArgumentOutOfRangeException("index");
                Marshal.Copy(input, offset, memory, size);
                uint result = init != null ? init() : proc(arg);
                byte[] output = (byte[])input.Clone();
                Marshal.Copy(memory, output, offset, size);
                // Packets use preferred VAs. Rebase only new code pointers,
                // leaving CPU flags and previously installed words untouched.
                if (init != null && result != 0) result = unchecked(result - delta);
                for (int i = 0; i < size; i += 4) {
                    if (i > 0x128 - 0x58 && i < 0x19c - 0x58) continue;
                    uint word = BitConverter.ToUInt32(output, offset + i);
                    if (word != BitConverter.ToUInt32(input, offset + i)) {
                        BitConverter.GetBytes(unchecked(word - delta)).CopyTo(output, offset + i);
                    }
                }
                WriteResult(result, output);
            }
        } finally {
            Marshal.Copy(saved, 0, memory, size);
        }
    }

    // Two DWORDs: initial state and either a seed or a number of consecutive calls.
    private static void RunRng(IntPtr entry, IntPtr memory, bool seed, List<byte[]> inputs)
    {
        var set = seed ? (SeedEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(SeedEntry)) : null;
        var next = seed ? null : (OriginalEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(OriginalEntry));
        int saved = Marshal.ReadInt32(memory);
        try {
            foreach (byte[] packet in inputs) {
                if (packet.Length != 8) throw new FormatException("Expected two RNG words.");
                Marshal.Copy(packet, 0, memory, 4);
                uint arg = BitConverter.ToUInt32(packet, 4);
                uint result = 0;
                if (seed) {
                    result = set(arg);
                } else {
                    if (arg == 0 || arg > 1000000) throw new FormatException("Invalid RNG vector length.");
                    for (uint i = 0; i < arg; ++i) result = next();
                }
                Marshal.Copy(memory, packet, 0, 4);
                WriteResult(result, packet);
            }
        } finally {
            Marshal.WriteInt32(memory, saved);
        }
    }

    // MisLoad.dll 0x2aa0. The last output word is relative to the TRF6 pool.
    private static void RunTrfRow(TrfRowEntry entry, byte[] input)
    {
        if (input.Length != 184 || BitConverter.ToInt32(input, 52) != 2 ||
            BitConverter.ToInt32(input, 56) != 76 || BitConverter.ToInt32(input, 60) != 156 ||
            BitConverter.ToInt32(input, 68) != 160 || BitConverter.ToInt32(input, 72) != 168 ||
            BitConverter.ToUInt16(input, 108) >= 2 || BitConverter.ToUInt16(input, 148) >= 2 ||
            BitConverter.ToUInt16(input, 160) >= 16 || BitConverter.ToUInt16(input, 164) >= 16) {
            throw new FormatException("Invalid two-row TRF packet.");
        }
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr packet = pinned.AddrOfPinnedObject();
            int[] slots = { 56, 60, 68, 72 };
            foreach (int slot in slots) {
                Marshal.WriteIntPtr(packet, slot, IntPtr.Add(packet, Marshal.ReadInt32(packet, slot)));
            }
            byte result = entry(IntPtr.Add(packet, 36), Marshal.ReadInt32(packet), IntPtr.Add(packet, 4));
            if (result != 0) {
                Marshal.WriteInt32(packet, 32, unchecked(Marshal.ReadInt32(packet, 32) - IntPtr.Add(packet, 168).ToInt32()));
            }
            foreach (int slot in slots) {
                Marshal.WriteInt32(packet, slot, unchecked(Marshal.ReadInt32(packet, slot) - packet.ToInt32()));
            }
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    // The two table pointers are packet-relative. Addresses inside rows are
    // opaque 32-bit results. Neither accessor dereferences those addresses.
    private static void RunTrfGroup(TrfGroupEntry entry, byte[] input)
    {
        const int header = 8 + 0x4c;
        if (input.Length < header) {
            throw new FormatException("Truncated TRF context.");
        }
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr packet = pinned.AddrOfPinnedObject();
            IntPtr context = IntPtr.Add(packet, 8);
            foreach (int slot in new int[] { 0x40, 0x48 }) {
                int count = Marshal.ReadInt32(context, slot - 4);
                int offset = Marshal.ReadInt32(context, slot);
                if (offset < header || offset > input.Length || count > (input.Length - offset) / 8) {
                    throw new FormatException("TRF group table outside packet.");
                }
                Marshal.WriteIntPtr(context, slot, IntPtr.Add(packet, offset));
            }
            uint result = entry(context, Marshal.ReadInt32(packet), IntPtr.Add(packet, 4));
            // Convert back from the observed pointers so writes cannot be hidden.
            foreach (int slot in new int[] { 0x40, 0x48 }) {
                int offset = unchecked(Marshal.ReadInt32(context, slot) - packet.ToInt32());
                Marshal.WriteInt32(context, slot, offset);
            }
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    // Only self->model and model->nodes are dereferenced. The returned
    // address is a 32-bit value relative to the supplied slot base.
    private static void RunAniSlot(AniSlotEntry entry, byte[] input)
    {
        if (input.Length < 0x144 || BitConverter.ToInt32(input, 0x134) != 0x138) {
            throw new FormatException("Invalid AniMesh model offset or truncated header.");
        }
        uint lod = BitConverter.ToUInt32(input, 0);
        int state = BitConverter.ToInt32(input, 4);
        int nodes = BitConverter.ToInt32(input, 0x138);
        if (nodes != 0) {
            uint node = BitConverter.ToUInt32(input, 0x10);
            int row = state == -1 ? BitConverter.ToInt32(input, 0x24) : state;
            uint offset = unchecked(8 + 2 * (19 * node + 5 * (uint)row + lod));
            if (nodes < 0x144 || nodes > input.Length - 2 || offset > input.Length - nodes - 2) {
                throw new FormatException("AniMesh node word outside packet.");
            }
        }
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr packet = pinned.AddrOfPinnedObject();
            IntPtr self = IntPtr.Add(packet, 8);
            IntPtr model = IntPtr.Add(packet, 0x138);
            Marshal.WriteIntPtr(self, 0x12c, model);
            if (nodes != 0) {
                Marshal.WriteIntPtr(model, IntPtr.Add(packet, nodes));
            }
            uint result = entry(self, lod, state);
            Marshal.WriteInt32(self, 0x12c, unchecked(Marshal.ReadInt32(self, 0x12c) - packet.ToInt32()));
            int observed = Marshal.ReadInt32(model);
            Marshal.WriteInt32(model, observed == 0 ? 0 : unchecked(observed - packet.ToInt32()));
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    private static void RunAniStage(AniStageEntry entry, byte[] input)
    {
        const int nodes = 0x1b4;
        if (input.Length < nodes || BitConverter.ToInt32(input, 0x1b0) != nodes) {
            throw new FormatException("Invalid AniMesh stage header.");
        }
        uint node = BitConverter.ToUInt32(input, 0);
        uint stage = BitConverter.ToUInt32(input, 4);
        uint offset = unchecked(node * 0x130 + 0x1c);
        if (offset > input.Length - nodes - 4) {
            throw new FormatException("AniMesh stage word outside packet.");
        }
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr packet = pinned.AddrOfPinnedObject();
            IntPtr self = IntPtr.Add(packet, 8);
            Marshal.WriteIntPtr(self, 0x1a8, IntPtr.Add(packet, nodes));
            uint result = entry(self, node, stage);
            int observed = Marshal.ReadInt32(self, 0x1a8);
            Marshal.WriteInt32(self, 0x1a8, unchecked(observed - packet.ToInt32()));
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    private static void RunObjectKind(ObjectEntry entry, IntPtr table, int rva, byte[] input)
    {
        if (input.Length != 0x7bc || BitConverter.ToInt32(input, 0) != rva) {
            throw new FormatException("Invalid object type packet or vtable RVA.");
        }
        GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
        try {
            IntPtr self = pinned.AddrOfPinnedObject();
            Marshal.WriteIntPtr(self, table);
            uint result = entry(self);
            int observed = Marshal.ReadInt32(self);
            Marshal.WriteInt32(self, unchecked(observed - table.ToInt32() + rva));
            WriteResult(result, input);
        } finally {
            pinned.Free();
        }
    }

    private static void RunWorldInput(IntPtr entry, int rva, IntPtr memory, int capacity, List<byte[]> inputs)
    {
        int size = rva == 0x145a0 ? 700 : rva == 0x14760 ? 12 : 4;
        int length = size == 700 ? 704 : size == 12 ? 24 : 4;
        if (capacity < size) throw new ArgumentOutOfRangeException("RVA");
        byte[] saved = new byte[size];
        Marshal.Copy(memory, saved, 0, size);
        try {
            foreach (byte[] input in inputs) {
                if (input.Length != length) throw new FormatException("Invalid World3D input packet.");
                Marshal.Copy(input, 0, memory, size);
                uint result = 0;
                if (rva == 0x145a0) {
                    uint index = BitConverter.ToUInt32(input, size);
                    if (index >= size) throw new ArgumentOutOfRangeException("index");
                    result = ((KeyEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(KeyEntry)))(index);
                } else if (rva == 0x14760) {
                    int x, y, z;
                    result = ((MouseEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(MouseEntry)))(out x, out y, out z);
                    BitConverter.GetBytes(x).CopyTo(input, 12);
                    BitConverter.GetBytes(y).CopyTo(input, 16);
                    BitConverter.GetBytes(z).CopyTo(input, 20);
                } else {
                    ((LockEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(LockEntry)))();
                }
                Marshal.Copy(memory, input, 0, size);
                WriteResult(result, input);
            }
        } finally {
            Marshal.Copy(saved, 0, memory, size);
        }
    }

    private static void RunWorldRegistry(IntPtr entry, int entryRva, IntPtr memory, int memoryRva,
        int memoryCapacity, List<byte[]> inputs)
    {
        const int diagnosticOffset = 28;
        const int diagnosticSize = 128;
        if (memoryCapacity < diagnosticSize) {
            throw new ArgumentOutOfRangeException("RVA", "World3D diagnostic buffer falls outside the PE image.");
        }
        if (entryRva == 0x7820) {
            var pack = (WorldRegistryPackEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(WorldRegistryPackEntry));
            foreach (byte[] input in inputs) {
                if (input.Length != 16) {
                    throw new FormatException("World3D ID packing requires 16 bytes.");
                }
                uint result = pack(IntPtr.Zero, BitConverter.ToUInt32(input, 0), BitConverter.ToUInt32(input, 4),
                    BitConverter.ToUInt32(input, 8), BitConverter.ToUInt32(input, 12));
                WriteResult(result, input);
            }
            return;
        }

        WorldRegistryEntry read = null;
        WorldRegistrySetFlagsEntry setFlags = null;
        if (entryRva == 0x7920) {
            setFlags = (WorldRegistrySetFlagsEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(WorldRegistrySetFlagsEntry));
        } else {
            read = (WorldRegistryEntry)Marshal.GetDelegateForFunctionPointer(entry, typeof(WorldRegistryEntry));
        }

        foreach (byte[] input in inputs) {
            if (input.Length != diagnosticOffset + diagnosticSize) {
                throw new FormatException("World3D registry requires 156 bytes.");
            }
            uint id = BitConverter.ToUInt32(input, 0);
            int group = (int)((id >> 16) & 0xff);
            int index = (int)(id & 0xffff);
            bool validGroup = group < 8;
            if ((validGroup && index >= 3000) || (!validGroup && entryRva != 0x7860)) {
                throw new FormatException("World3D registry ID outside the supported table.");
            }

            int groupOffset = 0x1554a8 - memoryRva + 0xc7f8c * group;
            // The bound follows the last owner byte, so this also checks all slot fields.
            if (validGroup && groupOffset + 0xc738 > memoryCapacity - 4) {
                throw new ArgumentOutOfRangeException("RVA", "World3D registry group falls outside the PE image.");
            }
            var diagnostic = new { Address = memory, Offset = diagnosticOffset, Length = diagnosticSize };
            var fields = validGroup ? new[] {
                diagnostic,
                new { Address = IntPtr.Add(memory, groupOffset + 0xc738), Offset = 4, Length = 4 },
                new { Address = IntPtr.Add(memory, groupOffset + 4 * index), Offset = 8, Length = 4 },
                new { Address = IntPtr.Add(memory, groupOffset + 0x5dc0 + 4 * index), Offset = 12, Length = 4 },
                new { Address = IntPtr.Add(memory, groupOffset + 0xbb80 + index), Offset = 20, Length = 1 },
                new { Address = IntPtr.Add(memory, groupOffset + 0x2ee0 + 4 * index), Offset = 24, Length = 4 }
            } : new[] { diagnostic };
            byte[] initial = new byte[input.Length];
            foreach (var field in fields) {
                Marshal.Copy(field.Address, initial, field.Offset, field.Length);
            }
            try {
                foreach (var field in fields) {
                    Marshal.Copy(input, field.Offset, field.Address, field.Length);
                }
                uint result = setFlags != null
                    ? setFlags(IntPtr.Zero, id, BitConverter.ToUInt32(input, 16))
                    : read(IntPtr.Zero, id);
                foreach (var field in fields) {
                    Marshal.Copy(field.Address, input, field.Offset, field.Length);
                }
                WriteResult(result, input);
            } finally {
                foreach (var field in fields) {
                    Marshal.Copy(initial, field.Offset, field.Address, field.Length);
                }
            }
        }
    }

    private static void RunX87Vectors(string path, X87Abi abi, IntPtr entry, IntPtr memory,
        int memoryCapacity, List<byte[]> inputs)
    {
        IntPtr helper = LoadLibraryExW(path, IntPtr.Zero, SearchDllLoadDir | SearchSystem32);
        if (helper == IntPtr.Zero) {
            throw new Win32Exception(Marshal.GetLastWin32Error(), "LoadLibraryExW failed for " + path);
        }
        try {
            IntPtr export = GetProcAddress(helper, "InvokeX87");
            if (export == IntPtr.Zero) {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "Missing InvokeX87 in " + path);
            }
            var invoke = (X87Entry)Marshal.GetDelegateForFunctionPointer(export, typeof(X87Entry));
            foreach (byte[] input in inputs) {
                GCHandle pinned = GCHandle.Alloc(input, GCHandleType.Pinned);
                try {
                    uint result;
                    X87Status status = invoke(abi, entry, memory, memoryCapacity, pinned.AddrOfPinnedObject(),
                        input.Length, out result);
                    if (status != X87Status.Success) {
                        throw new InvalidOperationException(String.Format(
                            "InvokeX87({0}, {1} bytes) failed: {2}.", abi, input.Length, status));
                    }
                    WriteResult(result, input);
                } finally {
                    pinned.Free();
                }
            }
        } finally {
            if (!FreeLibrary(helper)) {
                throw new Win32Exception(Marshal.GetLastWin32Error(), "FreeLibrary failed for " + path);
            }
        }
    }

    private static void WriteResult(uint result, byte[] output)
    {
        Console.WriteLine("{0:x8}\t{1}", result, BitConverter.ToString(output).Replace("-", ""));
    }
}
'@

exit [FparkanOriginalOracle]::Run($path, [Convert]::ToInt32($Entry, 16), [Convert]::ToInt32($MemoryRva, 16), $Abi, $helperPath, $dependency)
