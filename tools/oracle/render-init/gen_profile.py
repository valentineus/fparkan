"""Generates the DirectDraw 7 profile and the expected launch state from the capture batch.

    python tools/oracle/render-init/gen_profile.py [--check] [batch folder]

Reads the CDB logs of the render-init capture batch (CaptureBatch.ps1, batch/*.cdb):
windowed-800x600x32, fullscreen-800x600x32 and fullscreen-800x600x16, each `native.log`.
Writes, formatted with rustfmt:

- adapters/fparkan-render-vulkan/src/ffi/dx7_profile.rs: the answers the original's runtime gave
  Ngi32.dll on this machine (read by the adapter's Dx7 model);
- adapters/fparkan-render-vulkan/src/ffi/dx7_launch.rs: the Ngi32.dll state the original reached
  (read by the replay tests only).

Every constant's comment names the log line it comes from and that line's marker; the
generator finds the lines by marker, so the references are right by construction, and
check_log_refs.py checks them again on the written files. Claims the comments make about the
logs ("each enumeration gave the same list", "the fullscreen list equals the windowed one")
are asserted here; the generator stops when a log does not support one. The few values the
batch did not print (CPUID leaves 0x80000000 / 0x80000001, the clipper, the HDC, the registry
key handle) are written here, each with the reason in its comment, and the breakpoint double
reports dropped from the state-call lists are listed in DOUBLE_REPORTS.

--check writes nothing and exits with 1 when a file differs from what it would write.
"""

import pathlib
import re
import subprocess
import textwrap
import sys

ROOT = pathlib.Path(__file__).resolve().parents[3]
FFI = ROOT / "adapters/fparkan-render-vulkan/src/ffi"
BATCH_NAME = "render-init-batch-20261213-103958"
WINDOWED = "windowed-800x600x32"
FULLSCREEN = "fullscreen-800x600x32"
FULLSCREEN16 = "fullscreen-800x600x16"
GENERATOR = "tools/oracle/render-init/gen_profile.py"
# SizeOfImage of the GOG Ngi32.dll (ld.cdb names the module by it).
NGI32_SIZE = 0x43000
# Comment text width: 100 columns less the indentation and "/// " of a nested module.
WRAP = 90
DUMP = re.compile(r"^([0-9a-f]{8})  ((?:[0-9a-f]{8} ?)+)$")


class Log:
    def __init__(self, folder, run):
        self.run = run
        text = (folder / run / "native.log").read_bytes().decode("latin-1")
        self.lines = [line.rstrip("\r") for line in text.split("\n")]

    def find(self, prefix, after=0):
        """0-based index of the first line at or after `after` that starts with `prefix`."""
        for k in range(after, len(self.lines)):
            if self.lines[k].startswith(prefix):
                return k
        raise LookupError(f"{self.run}: no line starts with {prefix!r} after {after + 1}")

    def find_all(self, prefix, after=0, before=None):
        end = len(self.lines) if before is None else before
        return [k for k in range(after, end) if self.lines[k].startswith(prefix)]

    def last_before(self, prefix, before):
        found = self.find_all(prefix, 0, before)
        if not found:
            raise LookupError(f"{self.run}: no {prefix!r} before {before + 1}")
        return found[-1]

    def dump(self, at, count=None):
        """Words of the `dd` dump following line `at`: contiguous addresses only. Debugger
        prompt lines and string lines before the dump are skipped."""
        k = at + 1
        while not DUMP.match(self.lines[k]):
            line = self.lines[k]
            if not (line.startswith("0:0") or re.match(r'^[0-9a-f]{8}  "', line)):
                raise ValueError(f"{self.run}:{k + 1}: no dump after line {at + 1}: {line!r}")
            k += 1
        words, address = [], None
        while k < len(self.lines):
            m = DUMP.match(self.lines[k])
            if not m:
                break
            start = int(m.group(1), 16)
            if address is not None and start != address:
                break
            row = [int(w, 16) for w in m.group(2).split()]
            words += row
            address = start + 4 * len(row)
            k += 1
        if count is not None:
            if len(words) < count:
                raise ValueError(f"{self.run}:{at + 1}: dump has {len(words)} words, not {count}")
            words = words[:count]
        return words

    def field(self, at, name):
        m = re.search(r"\b" + re.escape(name) + r"=([0-9a-f]+)", self.lines[at])
        if not m:
            raise ValueError(f"{self.run}:{at + 1}: no {name}= in {self.lines[at]!r}")
        return m.group(1)

    def hexfield(self, at, name):
        return int(self.field(at, name), 16)

    def register(self, at, name):
        """fpcw= / mxcsr= printed on the lines after `at`."""
        for k in range(at + 1, at + 8):
            if self.lines[k].startswith(name + "="):
                return int(self.lines[k].split("=")[1], 16)
        raise ValueError(f"{self.run}:{at + 1}: no {name}= after the line")


def value_of(line):
    """The value of a `==NAME=value` or `==NAME(args)=value more` line."""
    return line.lstrip("=").split("=", 1)[1].split()[0]


def ln(k):
    """1-based line number of a 0-based index."""
    return k + 1


# ---------------------------------------------------------------- Rust text


def hx(v):
    return f"0x{v >> 16:04x}_{v & 0xffff:04x}"


def array(words, fmt=hx):
    return "[" + ", ".join(fmt(w) for w in words) + "]"


def sparse(words):
    return "sparse(&[" + ", ".join(f"({k}, {hx(w)})" for k, w in enumerate(words) if w) + "])"


def doc(text):
    """A /// comment. A text with a line longer than WRAP is reflowed at WRAP columns,
    without breaking inside a `marker`."""
    lines = text.strip("\n").split("\n")
    if any(len(line) > WRAP for line in lines):
        joined = re.sub(r"`[^`]*`", lambda m: m.group(0).replace(" ", "\0"), " ".join(lines))
        lines = [
            line.replace("\0", " ")
            for line in textwrap.wrap(joined, WRAP, break_long_words=False, break_on_hyphens=False)
        ]
    return "".join(f"/// {line}".rstrip() + "\n" for line in lines)


def bytes_literal(data):
    out = []
    for b in data:
        if b == 0x5C:
            out.append("\\\\")
        elif b == 0x22:
            out.append('\\"')
        elif 0x20 <= b < 0x7F:
            out.append(chr(b))
        else:
            out.append(f"\\x{b:02x}")
    return 'b"' + "".join(out) + '"'


def module_doc(text):
    """A //! comment; paragraphs separated by blank lines, wrapped at 96 columns."""
    out = []
    for paragraph in text.strip("\n").split("\n\n"):
        if out:
            out.append("//!\n")
        words = " ".join(paragraph.split("\n"))
        out += [f"//! {line}\n" for line in textwrap.wrap(words, 96, break_long_words=False, break_on_hyphens=False)]
    return "".join(out)


def nested_visibility(text):
    """Items of the nested `fullscreen` modules are visible to the ffi module, like their
    parents' (`pub(super)` there would stop at the parent)."""
    return text.replace("pub(super) ", "pub(crate) ")


def const(name, ty, value, comment=None):
    return (doc(comment) if comment else "") + f"pub(super) const {name}: {ty} = {value};\n"


def rustfmt(text):
    result = subprocess.run(
        ["rustfmt", "--edition", "2021"],
        input=text.encode(),
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stderr.decode())
        raise SystemExit("rustfmt failed")
    return result.stdout.decode().replace("\r\n", "\n")


# ---------------------------------------------------------------- log facts


def state_calls(log):
    """The device-state reports between SetRenderTarget and CTOR_DONE: (line, [kind, a, b, c])."""
    start = log.find("==SetRenderTarget hr=")
    end = log.find("==CTOR_DONE")
    out = []
    for k in range(start, end):
        line = log.lines[k]
        p = line.split()
        if line.startswith("==SB SetTextureStageState"):
            call = [1, int(p[2]), int(p[3]), int(p[4], 16)]
        elif line.startswith("==SB SetRenderState"):
            call = [2, int(p[2]), int(p[3], 16), 0]
        elif line.startswith("==SB BeginStateBlock"):
            call = [3, 0, 0, 0]
        elif line.startswith("==SB EndStateBlock"):
            call = [4, log.hexfield(k, "handle"), 0, 0]
        elif line.startswith("VALIDATE_A"):
            call = [5, log.hexfield(k, "hr"), log.hexfield(k, "passes"), 0]
        elif line.startswith("GETRS "):
            call = [6, int(p[1]), log.hexfield(k, "v"), 0]
        elif line.startswith("==SETRS_6be0"):
            call = [7, int(p[1]), int(p[2], 16), 0]
        elif line.startswith("GETTSS "):
            call = [8, int(p[1]), int(p[2]), log.hexfield(k, "v")]
        else:
            continue
        for name in ("hr",):
            if f"{name}=" in line and log.hexfield(k, name) != 0:
                raise ValueError(f"{log.run}:{k + 1}: HRESULT not 0")
        out.append((k, call))
    return out


# Double reports of one breakpoint hit (see the STATE_CALLS comment): (run, line, the line it
# repeats, the line of the event between them or None).
DOUBLE_REPORTS = {
    WINDOWED: [(6970, 6968, 6969)],
    FULLSCREEN: [(7561, 7560, None), (7574, 7572, 7573)],
    FULLSCREEN16: [],
}


def deduplicated_state_calls(log):
    calls = state_calls(log)
    drops = {line: (repeats, between) for line, repeats, between in DOUBLE_REPORTS[log.run]}
    out = []
    for k, (index, call) in enumerate(calls):
        if ln(index) in drops:
            repeats, between = drops.pop(ln(index))
            previous_index, previous = calls[k - 1]
            assert ln(previous_index) == repeats and previous == call, (log.run, ln(index))
            gap = [ln(i) for i in range(previous_index + 1, index)]
            assert gap == ([] if between is None else [between]), (log.run, ln(index), gap)
            if between is not None:
                assert log.lines[between - 1].startswith("==W3D DllMain reason=2"), between
            continue
        out.append(call)
    assert not drops, drops
    return out


def initial_states(log):
    """Get answers for states that no Set outside a state block wrote before the Get, as the
    Dx7 model consumes them: (render [(state, value)], stage [(stage, type, value)])."""
    recording = False
    render, stage = {}, {}
    render_initial, stage_initial = [], []
    for _, call in state_calls(log):
        kind = call[0]
        if kind == 3:
            recording = True
        elif kind == 4:
            recording = False
        elif kind in (2, 7) and not recording:
            render[call[1]] = call[2]
        elif kind == 1 and not recording:
            stage[(call[1], call[2])] = call[3]
        elif kind == 6:
            if call[1] in render:
                assert render[call[1]] == call[2], ("render", call)
            else:
                render[call[1]] = call[2]
                render_initial.append((call[1], call[2]))
        elif kind == 8:
            key = (call[1], call[2])
            if key in stage:
                assert stage[key] == call[3], ("stage", call)
            else:
                stage[key] = call[3]
                stage_initial.append((call[1], call[2], call[3]))
    return render_initial, stage_initial


def drivers(log):
    """Per enumerated driver: its ENUMDRV lines and the answers of its objects."""
    out = []
    for at in log.find_all("ENUMDRV guid="):
        names = log.lines[at + 1]
        m = re.match(r"^ENUMDRV desc=(.*) name=(.*)$", names)
        guid = log.hexfield(at, "guid")
        guid_data = log.dump(at + 1, 4) if guid else [0, 0, 0, 0]
        create = log.find("==DD_CREATEEX", at)
        query = log.find("==DD_QI_D3D7", create)
        vid = log.find("==DD_VIDMEM", query)
        caps = log.find("==DD_CAPS", vid)
        record = log.hexfield(caps, "rec")
        rec = log.find("==DRVREC rec=", caps)
        assert log.hexfield(rec, "rec") == record
        devices = log.find_all("ENUMDEV desc=", caps, rec)
        hal = [k for k in devices if log.lines[k].endswith("name=Direct3D HAL")]
        tnl = [k for k in devices if log.lines[k].endswith("name=Direct3D T&L HAL")]
        hal_modes = log.find_all("ENUMMODE", hal[0], tnl[0])
        tnl_modes = log.find_all("ENUMMODE", tnl[0], rec)
        nodes = log.find_all("==DRVREC_MODE ", rec, log.find("==DRVREC_MODES", rec))
        out.append(
            dict(
                at=at,
                guid=guid,
                guid_data=guid_data,
                description=m.group(1).encode("latin-1"),
                name=m.group(2).encode("latin-1"),
                monitor=log.hexfield(at, "mon"),
                create=create,
                draw=log.hexfield(create, "dd7"),
                query=query,
                d3d=log.hexfield(query, "d3d7"),
                vid=vid,
                vid_mem=[log.hexfield(vid, "total"), log.hexfield(vid, "free")],
                record=record,
                caps_at=caps,
                hal_modes=len(hal_modes),
                nodes=[int(log.lines[k].split()[2], 16) for k in nodes],
                node_lines=nodes,
            )
        )
    return out


def new_sequence(log):
    """operator new answers in call order (see the NEW_SEQUENCE comment)."""
    sequence = []
    for driver in drivers(log):
        sequence.append(driver["record"])
        sequence += [None] * driver["hal_modes"]
        sequence += driver["nodes"]
    services = log.find("==SVC niGetD3DVideoModeList")
    sequence.append(log.hexfield(services, "list"))
    sequence.append(log.hexfield(log.find("==CTOR_DONE"), "renderer"))
    return sequence


def run_answers(log):
    """The answers that change from launch to launch."""
    globals_at = log.find("==GLOBALS 3a460")
    clip = log.find("==W3D ClipCursor rect=")
    cooperative = log.find("==SetCooperativeLevel hwnd=")
    query = log.find("==QI_D3D7 hr=")
    device = log.find("CREATEDEVICE hr=")
    z = log.find("==CreateSurface Z hr=")
    if log.find_all("==CreateSurface FLIPCHAIN hr="):
        primary = log.find("==CreateSurface FLIPCHAIN hr=")
        back = log.find("==GetAttachedSurface hr=")
        surfaces = [log.hexfield(primary, "primary"), log.hexfield(back, "back")]
    else:
        primary = log.find("==CreateSurface PRIMARY hr=")
        back = log.find("==CreateSurface BACK hr=")
        surfaces = [log.hexfield(primary, "primary"), log.hexfield(back, "back")]
    return dict(
        window=log.hexfield(cooperative, "hwnd"),
        window_at=cooperative,
        drivers=drivers(log),
        news=new_sequence(log),
        malloc=log.hexfield(log.find("==RAW_MALLOC"), "raw"),
        malloc_at=log.find("==RAW_MALLOC"),
        draw=log.dump(globals_at, 17)[8],
        globals_at=globals_at,
        surfaces=surfaces + [log.hexfield(z, "z")],
        primary_at=primary,
        back_at=back,
        z_at=z,
        d3d=log.hexfield(query, "d3d7"),
        query_at=query,
        device=log.hexfield(device, "device"),
        device_at=device,
        window_rect=[w - (1 << 32) if w >= 1 << 31 else w for w in log.dump(clip, 4)],
        clip_at=clip,
    )


def ngi32_base(log):
    views = log.find("==VIEWS NGI32=")
    return int(log.field(views, "NGI32"), 16), views


# ---------------------------------------------------------------- dx7_profile.rs


def profile(w, f):
    out = []
    emit = out.append
    W = WINDOWED + "/native.log"
    F = FULLSCREEN + "/native.log"
    base, views = ngi32_base(w)
    services_base = int(w.field(views, "services"), 16)
    world_base = int(w.field(views, "World3D"), 16)
    emit(
        module_doc(f"""The DirectDraw 7, Direct3D 7, Win32 and CRT answers Ngi32.dll got on this
machine at startup, as captured from the GOG build (Ngi32.dll SHA-256
bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5) under
CDB: Windows 11 (WOW64), AMD Radeon Pro WX 3200, desktop 3440x1440x32.

Generated by `{GENERATOR}` from the capture batch `target/oracle/{BATCH_NAME}`; regenerate
rather than edit by hand (`python {GENERATOR}`; `--check` compares). Every constant names
its capture as `native.log:line` and the marker on that line; a bare `native.log` is the
windowed 800x600x32 launch (`{W}`: Ngi32 at {base:#010x}, services at {services_base:#010x},
World3D at {world_base:#010x}), `{F}` the fullscreen one.
`tools/oracle/render-init/check_log_refs.py` checks every reference. Values that the batch
did not print are marked "not captured" with the reason they are what they are.

Addresses are those of the original 32-bit process: heap blocks, COM object pointers,
module handles and entry points. The 64-bit adapter cannot hold or call them; they are
opaque words that Ngi32 stores and compares, which is all it does with them.""")
        + f"""
use fparkan_x87::ngi32::construct::PixelFormat;
use fparkan_x87::ngi32::cpu::SystemInfo;
use fparkan_x87::ngi32::driver::{{Caps, DeviceDesc, Identifier, SurfaceDesc}};

/// Words of a mostly zero dump: (index, word) pairs, every other word 0.
const fn sparse<const N: usize>(words: &[(usize, u32)]) -> [u32; N] {{
    let mut out = [0; N];
    let mut k = 0;
    while k < words.len() {{
        out[words[k].0] = words[k].1;
        k += 1;
    }}
    out
}}

"""
    )
    run = run_answers(w)
    emit(const("WINDOW", "u32", hx(run["window"]),
               f"The game window (native.log:{ln(run['window_at'])} `==SetCooperativeLevel hwnd`)."))
    cx = w.find("==SM_CXSCREEN=")
    cy = w.find("==SM_CYSCREEN=")
    bits = w.find("==BITSPIXEL=")
    value = lambda k: int(value_of(w.lines[k]))
    emit(const(
        "DESKTOP", "(u32, u32, u32)", f"({value(cx)}, {value(cy)}, {value(bits)})",
        f"""GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN) and
GetDeviceCaps(BITSPIXEL) seen by Ngi32 0x583a..0x5854 (native.log:{ln(cx)} `==SM_CXSCREEN`,
:{ln(cy)} `==SM_CYSCREEN`, :{ln(bits)} `==BITSPIXEL`)."""))
    ddraw = w.find("==DLLMAIN LoadLibraryA(DDRAW)=")
    dsound = w.find("==DLLMAIN LoadLibraryA(DSOUND)=")
    emit(const(
        "MODULES", "[u32; 2]",
        array([int(value_of(w.lines[ddraw]), 16), int(value_of(w.lines[dsound]), 16)]),
        f"""LoadLibraryA("DDRAW") and LoadLibraryA("DSOUND") in DllMain 0x2da3 / 0x2dfe
(native.log:{ln(ddraw)} `==DLLMAIN LoadLibraryA(DDRAW)`, :{ln(dsound)} `==DLLMAIN LoadLibraryA(DSOUND)`)."""))
    procs_at = w.find("==DDRAW_FNPTRS 3a36c")
    procs = w.dump(procs_at, 8)
    emit(const(
        "DIRECT_DRAW_PROCS", "[u32; 4]", array(procs[:4]),
        f"""GetProcAddress of DirectDrawCreate, DirectDrawCreateEx, DirectDrawEnumerateA
and DirectDrawEnumerateExA (.data 0x3a36c..0x3a378) as DllMain stored them
(native.log:{ln(procs_at)} `==DDRAW_FNPTRS`)."""))
    emit(const(
        "DIRECT_SOUND_PROCS", "[u32; 2]", array(procs[4:6]),
        f"""GetProcAddress of DirectSoundCreate and DirectSoundEnumerateA (.data
0x3a37c, 0x3a380) (native.log:{ln(procs_at)} `==DDRAW_FNPTRS`)."""))
    attach = w.find("==DLLMAIN reason=1")
    emit(const(
        "ATTACH_FPU", "(u16, u32)",
        f"({w.register(attach, 'fpcw'):#x}, {hx(w.register(attach, 'mxcsr'))})",
        f"FPU control word and MXCSR at DllMain attach (native.log:{ln(attach)} `==DLLMAIN reason=1`)."))
    emit("\n// --- 0x15a90 processor detection\n\n")
    system = w.find("==CPU SYSTEM_INFO")
    emit(const(
        "SYSTEM_INFO", "SystemInfo", array(w.dump(system, 9)),
        f"""GetSystemInfo (native.log:{ln(system)} `==CPU SYSTEM_INFO`), dwProcessorType 586. A live 64-bit
adapter would see the native view (type 8664), not this WOW64 one."""))
    version = w.find("==CPU GetVersionExA=")
    assert w.lines[version].endswith("=00000001")
    emit(const(
        "OS_VERSION", "[u32; 5]", array(w.dump(version, 5)),
        f"""GetVersionExA: BOOL 1 and the first five dwords of OSVERSIONINFOA (size,
major, minor, build, platform) (native.log:{ln(version)} `==CPU GetVersionExA`). szCSDVersion was
not dumped; 0x15a90 does not read it."""))
    cpuid = w.find("==CPU CPUID0")
    leaf0 = [w.hexfield(cpuid, r) for r in ("eax", "ebx", "ecx", "edx")]
    leaf1_edx = w.hexfield(cpuid, "CPUID1.edx")
    emit(
        doc(f"""CPUID answers as [EAX, EBX, ECX, EDX]. Leaf 0 and the leaf-1 EDX are
captured (native.log:{ln(cpuid)} `==CPU CPUID0`); 0x15a90 reads nothing else of leaf 1, so its
EAX, EBX and ECX are 0 here. Leaves 0x80000000 / 0x80000001 were not
printed by the batch: their EAX / EDX are what CPUID returns on this
processor (same leaf-0/1 answers), consistent with the captured result
0x03028000 having bit 0x800000 clear.""")
        + "pub(super) const CPUID: [(u32, [u32; 4]); 4] = [\n"
        + f"    (0, {array(leaf0)}),\n"
        + f"    (1, [0, 0, 0, {hx(leaf1_edx)}]),\n"
        + "    (0x8000_0000, [0x8000_0027, 0, 0, 0]),\n"
        + "    (0x8000_0001, [0, 0, 0, 0x2fd3_fbff]),\n];\n"
    )
    probe = w.find("==CPU SSE_PROBE")
    assert w.lines[probe] == "==CPU SSE_PROBE completed"
    emit(const("SSE_PROBE_COMPLETES", "bool", "true",
               f"MOVLHPS completed (native.log:{ln(probe)} `==CPU SSE_PROBE completed`)."))

    emit("\n// --- Driver enumeration (niGetD3DDriverAmount 0x4b60 and its callbacks)\n\n")
    emit("""/// One DirectDraw driver as DirectDrawEnumerateExA offered it, with the
/// answers of the objects created for it.
pub(super) struct DriverAnswers {
    /// lpGUID (0 = the primary driver) and the 16 bytes it points to.
    pub(super) guid: u32,
    pub(super) guid_data: [u32; 4],
    pub(super) description: &'static [u8],
    pub(super) name: &'static [u8],
    pub(super) monitor: u32,
    /// IDirectDraw7 from DirectDrawCreateEx and IDirect3D7 from QueryInterface.
    pub(super) draw: u32,
    pub(super) d3d: u32,
    /// GetAvailableVidMem dwTotal, dwFree.
    pub(super) vid_mem: [u32; 2],
    pub(super) display: &'static SurfaceDesc,
    pub(super) caps: &'static Caps,
    pub(super) identifier: &'static Identifier,
    /// EnumDevices order: RGB, HAL, T&L HAL.
    pub(super) devices: [(&'static [u8], &'static [u8], &'static DeviceDesc); 3],
    /// EnumDisplayModes order (each enumeration gave the same list).
    pub(super) modes: &'static [SurfaceDesc; 20],
}

""")
    displays = w.find_all("==DD_DISPLAYMODE")
    dumps = [w.dump(k, 31) for k in displays]
    assert len(displays) == 2 and all(d == dumps[0] for d in dumps)
    emit(const("DISPLAY", "SurfaceDesc", sparse(dumps[0]),
               f"GetDisplayMode (native.log:{ln(displays[0])}, :{ln(displays[1])} `==DD_DISPLAYMODE`)."))
    caps = w.find_all("==DD_CAPS")
    dumps = [w.dump(k, 95) for k in caps]
    assert len(caps) == 2 and all(d == dumps[0] for d in dumps)
    emit(const(
        "CAPS", "Caps", sparse(dumps[0]),
        f"""GetCaps, driver caps (native.log:{ln(caps[0])}, :{ln(caps[1])} `==DD_CAPS`, dumped at record +0x294
where the call wrote them). No HEL caps were asked for."""))
    ids = w.find_all("==DD_DEVICEID")
    dumps = [w.dump(k, 0x10C) for k in ids]
    assert all(d == dumps[0] for d in dumps)
    emit(const(
        "IDENTIFIER", "Identifier", sparse(dumps[0]),
        f"""GetDeviceIdentifier, every call of both drivers ({", ".join(
            ("native.log:" if k == 0 else ":") + str(ln(at)) for k, at in enumerate(ids))} `==DD_DEVICEID`):
"aticfx32.dll", "AMD Radeon Pro WX 3200 Series", vendor 0x1002, device 0x6981, subsystem
0x2b0d1028, revision 0x10, WHQL 1."""))
    found = {}
    for name in ("RGB Emulation", "Direct3D HAL", "Direct3D T&L HAL"):
        lines = [k for k in w.find_all("ENUMDEV desc=") if w.lines[k].endswith("name=" + name)]
        dumps = [w.dump(k, 59) for k in lines]
        assert len(lines) == 2 and all(d == dumps[0] for d in dumps), name
        found[name] = (lines, dumps[0], w.lines[lines[0]])
    for const_name, name in (("RGB_DESC", "RGB Emulation"), ("HAL_DESC", "Direct3D HAL"),
                             ("TNL_DESC", "Direct3D T&L HAL")):
        lines, words, _ = found[name]
        emit(const(
            const_name, "DeviceDesc", array(words),
            f"EnumDevices, D3DDEVICEDESC7 of {name} (native.log:{ln(lines[0])}, :{ln(lines[1])} `ENUMDEV`)."))
    driver_list = drivers(w)
    mode_lists = []
    for driver in driver_list:
        rec = w.find("==DRVREC rec=", driver["caps_at"])
        hal = next(k for k in w.find_all("ENUMDEV desc=", driver["caps_at"], rec)
                   if w.lines[k].endswith("name=Direct3D HAL"))
        tnl = next(k for k in w.find_all("ENUMDEV desc=", driver["caps_at"], rec)
                   if w.lines[k].endswith("name=Direct3D T&L HAL"))
        mode_lists.append(w.find_all("ENUMMODE", hal, tnl))
        mode_lists.append(w.find_all("ENUMMODE", tnl, rec))
    modes = [[w.dump(k, 31) for k in lines] for lines in mode_lists]
    assert all(m == modes[0] and len(m) == 20 for m in modes)
    emit(
        doc(f"""EnumDisplayModes, the 20 DDSURFACEDESC2 ({", ".join(
            ("native.log:" if k == 0 else ":") + str(ln(lines[0])) for k, lines in enumerate(mode_lists))} `ENUMMODE`).""")
        + "pub(super) const MODES: [SurfaceDesc; 20] = [\n"
        + "".join(f"    {sparse(m)},\n" for m in modes[0])
        + "];\n"
    )
    devices = (
        "        devices: [\n"
        + "".join(
            f"            ({bytes_literal(found[n][2].split('desc=')[1].rsplit(' name=', 1)[0].encode('latin-1'))}, "
            f"{bytes_literal(n.encode())}, &{c}),\n"
            for c, n in (("RGB_DESC", "RGB Emulation"), ("HAL_DESC", "Direct3D HAL"),
                         ("TNL_DESC", "Direct3D T&L HAL"))
        )
        + "        ],\n"
    )
    emit("""/// The drivers in DirectDrawEnumerateExA order: the primary display driver
/// (description CP1251) and \\\\.\\DISPLAY8, which 0x4c70 frees as a duplicate.
pub(super) const DRIVERS: [DriverAnswers; 2] = [
""")
    assert len(driver_list) == 2
    for driver in driver_list:
        emit(
            f"    // native.log:{ln(driver['at'])} `ENUMDRV`, :{ln(driver['create'])} `==DD_CREATEEX`,\n"
            f"    // :{ln(driver['query'])} `==DD_QI_D3D7`, :{ln(driver['vid'])} `==DD_VIDMEM`.\n"
            + "    DriverAnswers {\n"
            + f"        guid: {hx(driver['guid'])},\n"
            + f"        guid_data: {array(driver['guid_data'])},\n"
            + f"        description: {bytes_literal(driver['description'])},\n"
            + f"        name: {bytes_literal(driver['name'])},\n"
            + f"        monitor: {hx(driver['monitor'])},\n"
            + f"        draw: {hx(driver['draw'])},\n"
            + f"        d3d: {hx(driver['d3d'])},\n"
            + f"        vid_mem: {array(driver['vid_mem'])},\n"
            + "        display: &DISPLAY,\n        caps: &CAPS,\n        identifier: &IDENTIFIER,\n"
            + devices
            + "        modes: &MODES,\n    },\n"
        )
    emit("];\n")

    emit("\n// --- CRT heap\n\n")
    services = w.find("==SVC niGetD3DVideoModeList")
    ctor_done = w.find("==CTOR_DONE")
    emit(news_const("NEW_SEQUENCE", w, run, services, ctor_done, ""))
    emit(const("MALLOC", "u32", hx(run["malloc"]),
               f"_malloc(0x814) of 0x2a10 (native.log:{ln(run['malloc_at'])} `==RAW_MALLOC`)."))

    emit("\n// --- Constructor 0x5e10 and its helpers\n\n")
    emit(const("DRAW", "u32", hx(run["draw"]),
               f"""The IDirectDraw7 of the constructor's DirectDrawCreateEx (native.log:{ln(run['globals_at'])} `==GLOBALS`
0x3a480)."""))
    emit(const(
        "SURFACES", "[u32; 3]", array(run["surfaces"]),
        f"""CreateSurface PRIMARY (native.log:{ln(run['primary_at'])} `==CreateSurface PRIMARY`), BACK
(:{ln(run['back_at'])} `==CreateSurface BACK`), Z (:{ln(run['z_at'])} `==CreateSurface Z`)."""))
    emit(const("D3D", "u32", hx(run["d3d"]),
               f"QueryInterface(IID_IDirect3D7) of 0x8e70 (native.log:{ln(run['query_at'])} `==QI_D3D7`)."))
    device_at = run["device_at"]
    emit(
        doc(f"""CreateDevice (native.log:{ln(device_at)} `CREATEDEVICE`), and the FPU control word and MXCSR
right after it (the runtime set them; DllMain saw 0x027f / 0x1f80,
native.log:{ln(attach)} `==DLLMAIN reason=1`).""")
        + f"pub(super) const DEVICE: u32 = {hx(run['device'])};\n"
        + f"pub(super) const CREATE_DEVICE_FPU: (u16, u32) = "
        f"({w.register(device_at, 'fpcw'):#x}, {hx(w.register(device_at, 'mxcsr'))});\n"
    )
    clipper = w.find("==CreateClipper")
    emit(const(
        "CLIPPER", "u32", "0x00a0_c11f",
        f"""Not captured: the IDirectDrawClipper of 0x8c50 (native.log:{ln(clipper)} `==CreateClipper` printed
only the HRESULT). 0x8c50 passes it to SetHWnd and SetClipper and
releases it; nothing stores it."""))
    emit(const("DC", "u32", "0x0101_0a2b",
               """Not captured: the HDC of GetDC at 0x5843, passed only to GetDeviceCaps
and ReleaseDC."""))
    ctor = w.dump(ctor_done, 0x233)
    rect = ctor[6:10]
    emit(const(
        "CLIENT_RECT", "[i32; 4]", "[" + ", ".join(str(v) for v in rect) + "]",
        f"""Not captured: GetClientRect at 0x6620. {{{", ".join(str(v) for v in rect)}}} is what the
object holds at +0x18..+0x24 in native.log:{ln(ctor_done)} `==CTOR_DONE`, where 0x6620 stores
the rectangle unchanged."""))
    registry = w.find("==AFTER_REGISTRY")
    assert w.dump(registry, 16)[1:13] == [0] * 12
    emit(const(
        "REG_OPEN_KEY", "u32", "2",
        f"""Not captured: RegOpenKeyExA(HKCU\\Software\\Nikita\\NgiTool) gives
ERROR_FILE_NOT_FOUND; the key does not exist on this machine (checked
with Test-Path) and every registry word stays 0 (native.log:{ln(registry)} `==AFTER_REGISTRY`)."""))
    emit(const(
        "REG_KEY", "u32", "0x0000_0d0c",
        """Not captured (the key does not exist here, see [`REG_OPEN_KEY`]): the HKEY
RegOpenKeyExA hands out when it succeeds. Ngi32 0x2b70 only passes it back to
RegQueryValueExA and RegCloseKey, so any value gives the same result."""))
    primary_request = w.find("==CreateSurface PRIMARY desc")
    back_request = w.find("==CreateSurface BACK desc")
    flip_request = f.find("==CreateSurface FLIPCHAIN desc")
    emit(const(
        "PRIMARY_REQUEST", "SurfaceDesc", sparse(w.dump(primary_request, 31)),
        f"""The DDSURFACEDESC2 0x8c50 passes to CreateSurface for the windowed primary
(native.log:{ln(primary_request)} `==CreateSurface PRIMARY desc`)."""))
    emit(const(
        "BACK_REQUEST", "SurfaceDesc", sparse(w.dump(back_request, 31)),
        f"""The DDSURFACEDESC2 0x8c50 passes to CreateSurface for the windowed back
buffer (native.log:{ln(back_request)} `==CreateSurface BACK desc`); its height and width [2], [3]
are the client rectangle's."""))
    emit(const(
        "FLIP_CHAIN_REQUEST", "SurfaceDesc", sparse(f.dump(flip_request, 31)),
        f"""The DDSURFACEDESC2 0x8c50 passes to CreateSurface for the fullscreen flip
chain ({F}:{ln(flip_request)} `==CreateSurface FLIPCHAIN desc`):
DDSD_CAPS | DDSD_BACKBUFFERCOUNT, one back buffer, PRIMARYSURFACE | FLIP |
COMPLEX | 3DDEVICE."""))
    back_desc = w.find("SURFDESC_BACK")
    emit(const(
        "BACK_DESC", "SurfaceDesc", array(w.dump(back_desc, 31)),
        f"GetSurfaceDesc of the windowed back buffer (native.log:{ln(back_desc)} `SURFDESC_BACK`)."))
    flip_back = f.find("SURFDESC_BACK")
    emit(const(
        "FLIP_BACK_DESC", "SurfaceDesc", array(f.dump(flip_back, 31)),
        f"""GetSurfaceDesc of the fullscreen flip chain's back buffer
({F}:{ln(flip_back)} `SURFDESC_BACK`): the surface GetAttachedSurface
returned, caps BACKBUFFER | COMPLEX | FLIP | 3DDEVICE | VIDEOMEMORY | LOCALVIDMEM."""))
    attached = f.find("==GetAttachedSurface caps")
    assert f.dump(attached, 4) == [4, 0, 0, 0]
    emit(const(
        "ATTACHED_CAPS", "[u32; 4]", array([4, 0, 0, 0]),
        f"""The DDSCAPS2 of GetAttachedSurface on the flip chain, DDSCAPS_BACKBUFFER
({F}:{ln(attached)} `==GetAttachedSurface caps`)."""))
    textures = w.find_all("ENUMTEX", w.find("==CreateDevice"), w.find("==EnumTextureFormats"))
    emit(
        doc(f"EnumTextureFormats, DDPIXELFORMAT in callback order (native.log:{ln(textures[0])} `ENUMTEX`).")
        + f"pub(super) const TEXTURE_FORMATS: [PixelFormat; {len(textures)}] = [\n"
        + "".join(f"    {array(w.dump(k, 8))},\n" for k in textures)
        + "];\n"
    )
    zs = w.find_all("ENUMZ", w.find("==EnumZBufferFormats 1 desc"), w.find("==EnumZBufferFormats 1 hr"))
    emit(
        doc(f"EnumZBufferFormats, DDPIXELFORMAT in callback order (native.log:{ln(zs[0])} `ENUMZ`).")
        + f"pub(super) const Z_FORMATS: [PixelFormat; {len(zs)}] = [\n"
        + "".join(f"    {array(w.dump(k, 8))},\n" for k in zs)
        + "];\n"
    )
    validates = [(c[1], c[2]) for _, c in state_calls(w) if c[0] == 5]
    first_validate = w.find("VALIDATE_A")
    assert all(v == validates[0] for v in validates)
    emit(const(
        "VALIDATE", f"[(u32, u32); {len(validates)}]", f"[{validates[0]}; {len(validates)}]",
        f"ValidateDevice HRESULT and passes, in call order (native.log:{ln(first_validate)} `VALIDATE_A`)."))
    render, stage = initial_states(w)
    gets = [c for _, c in state_calls(w) if c[0] == 6]
    others = sorted({c[1] for c in gets} - {s for s, _ in render})
    first_get = w.find("GETRS ")
    emit(
        doc(f"""GetRenderState answers (native.log:{ln(first_get)} `GETRS`, all hr 0) for the states the
constructor reads before it sets them: the device's initial values. The
two others ({", ".join(map(str, others))}) are what 0x6940 set; the model answers them itself.""")
        + f"pub(super) const RENDER_STATE_INITIAL: [(u32, u32); {len(render)}] = [\n"
        + "".join(f"    ({s}, {hx(v)}),\n" for s, v in render)
        + "];\n"
    )
    assert len(others) == 2
    first_stage = w.find("GETTSS ")
    emit(
        doc(f"""GetTextureStageState answers (native.log:{ln(first_stage)} `GETTSS`, all hr 0) for the (stage,
type) pairs read before any SetTextureStageState outside a state block.""")
        + f"pub(super) const STAGE_STATE_INITIAL: [(u32, u32, u32); {len(stage)}] = [\n"
        + "".join(f"    ({s}, {t}, {hx(v)}),\n" for s, t, v in stage)
        + "];\n"
    )
    emit("\n// --- World3D stdNewScreenSize 0x142a0\n\n")
    emit(const(
        "WINDOW_RECT", "[i32; 4]", "[" + ", ".join(map(str, run["window_rect"])) + "]",
        f"GetWindowRect(hwnd) before ClipCursor (native.log:{ln(run['clip_at'])} `==W3D ClipCursor rect`)."))

    # The fullscreen launch: the machine answers above are the same, the per-launch ones not.
    check_same_machine(w, f)

    fs = run_answers(f)
    fs_drivers = fs["drivers"]
    emit(f"""
/// The answers of the fullscreen 800x600x32 launch that differ from the
/// windowed one: the window, the heap blocks and the COM objects (every
/// other answer above is the same in `{F}`; the generator checks it).
pub(super) mod fullscreen {{
""")
    nested = len(out)
    emit(const("WINDOW", "u32", hx(fs["window"]),
               f"The game window ({F}:{ln(fs['window_at'])} `==SetCooperativeLevel hwnd`)."))
    emit(
        doc("The IDirectDraw7 and IDirect3D7 of each enumerated driver ("
            + ", ".join(f"{F if k == 0 else ''}:{ln(d['create'])} `==DD_CREATEEX`, :{ln(d['query'])} `==DD_QI_D3D7`"
                        for k, d in enumerate(fs_drivers))
            + ").")
        + "pub(super) const DRIVER_OBJECTS: [(u32, u32); 2] = ["
        + ", ".join(f"({hx(d['draw'])}, {hx(d['d3d'])})" for d in fs_drivers)
        + "];\n"
    )
    emit(news_const("NEW_SEQUENCE", f, fs, f.find("==SVC niGetD3DVideoModeList"), f.find("==CTOR_DONE"), F))
    emit(const("MALLOC", "u32", hx(fs["malloc"]),
               f"_malloc(0x814) of 0x2a10 ({F}:{ln(fs['malloc_at'])} `==RAW_MALLOC`)."))
    emit(const("DRAW", "u32", hx(fs["draw"]),
               f"The constructor's IDirectDraw7 ({F}:{ln(fs['globals_at'])} `==GLOBALS` 0x3a480)."))
    emit(const(
        "SURFACES", "[u32; 3]", array(fs["surfaces"]),
        f"""The flip chain's primary ({F}:{ln(fs['primary_at'])} `==CreateSurface FLIPCHAIN`),
its back buffer (:{ln(fs['back_at'])} `==GetAttachedSurface`) and the Z-buffer (:{ln(fs['z_at'])} `==CreateSurface Z`)."""))
    emit(const("D3D", "u32", hx(fs["d3d"]),
               f"QueryInterface(IID_IDirect3D7) of 0x8e70 ({F}:{ln(fs['query_at'])} `==QI_D3D7`)."))
    fs_device = fs["device_at"]
    assert (f.register(fs_device, "fpcw"), f.register(fs_device, "mxcsr")) == (
        w.register(device_at, "fpcw"), w.register(device_at, "mxcsr"))
    emit(const("DEVICE", "u32", hx(fs["device"]),
               f"""CreateDevice ({F}:{ln(fs_device)} `CREATEDEVICE`; the FPU control word and
MXCSR after it are [`super::CREATE_DEVICE_FPU`])."""))
    emit(const(
        "WINDOW_RECT", "[i32; 4]", "[" + ", ".join(map(str, fs["window_rect"])) + "]",
        f"GetWindowRect(hwnd) before ClipCursor ({F}:{ln(fs['clip_at'])} `==W3D ClipCursor rect`)."))
    emit("}\n")
    return "".join(out[:nested]) + nested_visibility("".join(out[nested:]))


def news_const(name, log, run, services, ctor_done, prefix):
    first, second = run["drivers"]
    p = prefix + ":" if prefix else "native.log:"
    text = doc(f"""operator new answers in call order: per driver its record ({p}{ln(first['caps_at'])} `==DD_CAPS`,
:{ln(second['caps_at'])} `==DD_CAPS`), then `None` for the {first['hal_modes']} HAL mode nodes that 0x5040 frees
when the T&L device replaces HAL (not captured: any address that does not
overlap a live block gives the same result), then the {len(first['nodes'])} T&L mode nodes
(:{ln(first['node_lines'][0])} `==DRVREC_MODE`, :{ln(second['node_lines'][0])} `==DRVREC_MODE`, dumped before 0x4c70
links or frees the record); then the mode array (:{ln(services)} `==SVC niGetD3DVideoModeList`)
and the renderer (:{ln(ctor_done)} `==CTOR_DONE`).""")
    news = run["news"]
    return (
        text
        + f"pub(super) const {name}: [Option<u32>; {len(news)}] = [\n"
        + "".join(f"    {'None' if v is None else 'Some(' + hx(v) + ')'},\n" for v in news)
        + "];\n"
    )


def check_same_machine(w, other):
    """The machine answers of the profile are the same in another launch."""
    same = [
        ("==CPU SYSTEM_INFO", 9),
        ("==CPU GetVersionExA=", 5),
        ("==DD_DISPLAYMODE", 31),
        ("==DD_CAPS", 95),
        ("==DD_DEVICEID", 0x10C),
    ]
    for marker, count in same:
        assert [w.dump(k, count) for k in w.find_all(marker)] == [
            other.dump(k, count) for k in other.find_all(marker)
        ], (other.run, marker)
    for marker in ("==CPU CPUID0", "==CPU SSE_PROBE", "==DLLMAIN LoadLibraryA", "==SM_"):
        assert [w.lines[k] for k in w.find_all(marker)] == [
            other.lines[k] for k in other.find_all(marker)
        ] or marker == "==SM_", (other.run, marker)
    for marker, count in (("ENUMDEV desc=", 59), ("ENUMMODE", 31), ("ENUMZ", 8)):
        assert [w.dump(k, count) for k in w.find_all(marker)] == [
            other.dump(k, count) for k in other.find_all(marker)
        ], (other.run, marker)
    ctor = lambda log: log.find("==CreateDevice")
    tex = lambda log: [log.dump(k, 8) for k in log.find_all("ENUMTEX", ctor(log), log.find("==EnumTextureFormats"))]
    assert tex(w) == tex(other), other.run
    for k, (a, b) in enumerate(zip(drivers(w), drivers(other))):
        for key in ("guid", "guid_data", "description", "name", "monitor", "hal_modes"):
            assert a[key] == b[key], (other.run, k, key)
        if other.run != FULLSCREEN16:
            assert a["vid_mem"] == b["vid_mem"], (other.run, k)
    assert initial_states(w) == initial_states(other), other.run
    assert [c for _, c in state_calls(w) if c[0] == 5] == [c for _, c in state_calls(other) if c[0] == 5]
    fpu = lambda log: [log.register(log.find("==DLLMAIN reason=1"), r) for r in ("fpcw", "mxcsr")]
    assert fpu(w) == fpu(other), other.run


# ---------------------------------------------------------------- dx7_launch.rs


def launch(w, f, f16):
    out = []
    emit = out.append
    W = WINDOWED + "/native.log"
    F = FULLSCREEN + "/native.log"
    base, views = ngi32_base(w)
    emit(
        module_doc(f"""Ngi32.dll state after the windowed 800x600x32 startup of the original on this
machine, for the replay test on [`super::dx7::Dx7::captured`], and after the fullscreen
800x600x32 one ([`fullscreen`]). Generated by `{GENERATOR}` from
`target/oracle/{BATCH_NAME}`; regenerate rather than edit by hand. Each constant names its
`native.log:line` and the marker on that line; a bare `native.log` is `{W}`. Ngi32 ran at
{base:#010x}; image VAs in these dumps are relocated to 0x10000000 by [`relocate`] where a
test compares them.""")
        + f"""
#![allow(dead_code)]

/// Ngi32.dll base of the capture (native.log:{ln(views)} `==VIEWS NGI32`).
pub(super) const BASE: u32 = {hx(base)};
/// End of the image mapping (SizeOfImage {NGI32_SIZE:#x}).
pub(super) const END: u32 = {hx(base + NGI32_SIZE)};

/// An image VA of the capture as the port's image at 0x10000000 has it;
/// other words unchanged.
pub(super) fn relocate(word: u32) -> u32 {{
    if (BASE..END).contains(&word) {{
        word - BASE + 0x1000_0000
    }} else {{
        word
    }}
}}

const fn sparse<const N: usize>(words: &[(usize, u32)]) -> [u32; N] {{
    let mut out = [0; N];
    let mut k = 0;
    while k < words.len() {{
        out[words[k].0] = words[k].1;
        k += 1;
    }}
    out
}}

"""
    )
    result = w.find("==CPU RESULT")
    emit(const("FEATURES", "u32", hx(w.hexfield(result, "esi")),
               f"0x15a90 result (native.log:{ln(result)} `==CPU RESULT`)."))
    data_cpu = w.find("==DATA_AFTER_CPU 3a058")
    emit(const(
        "DATA_AFTER_CPU", "[u32; 197]", sparse(w.dump(data_cpu, 197)),
        f""".data 0x3a058..0x3a36c at DllMain 0x2e2e, before the feature word is
stored (native.log:{ln(data_cpu)} `==DATA_AFTER_CPU 3a058`)."""))
    procs = w.find("==DATA_AFTER_CPU 3a36c")
    emit(const("PROCS_AFTER_CPU", "[u32; 8]", array(w.dump(procs, 8)),
               f".data 0x3a36c..0x3a38c at the same point (native.log:{ln(procs)} `==DATA_AFTER_CPU 3a36c`)."))
    registry = w.find("==AFTER_REGISTRY")
    emit(const("AFTER_REGISTRY", "[u32; 16]", array(w.dump(registry, 16)),
               f".data 0x3a158..0x3a198 after the registry read 0x2b70(1) (native.log:{ln(registry)} `==AFTER_REGISTRY`)."))
    flags = [w.find(f"==DISPATCH_FLAGS {n}") for n in range(1, 5)]
    emit(
        doc(f"""The flags 0x3a15c..0x3a16c before each init_dispatch call 0x2f90 of DllMain
({", ".join(("native.log:" if k == 0 else ":") + str(ln(at)) for k, at in enumerate(flags))} `==DISPATCH_FLAGS n`).""")
        + "pub(super) const DISPATCH_FLAGS: [[u32; 5]; 4] = [\n"
        + "".join(f"    {array(w.dump(k, 5))},\n" for k in flags)
        + "];\n"
    )
    datas = [w.find(f"==DISPATCH_DATA {n}") for n in range(1, 5)]
    attach = w.find("==ATTACH_DATA 3a058")
    assert w.dump(attach, 197) == w.dump(datas[3], 197)
    emit(
        doc(f""".data 0x3a058..0x3a36c after each init_dispatch call 0x2f90 of DllMain
({", ".join(("native.log:" if k == 0 else ":") + str(ln(at)) for k, at in enumerate(datas))} `==DISPATCH_DATA n`). The dump after
the rsqrt table loop (:{ln(attach)} `==ATTACH_DATA`) equals the fourth.""")
        + "pub(super) const DISPATCH_DATA: [[u32; 197]; 4] = [\n"
        + "".join(f"    {array(w.dump(k, 197))},\n" for k in datas)
        + "];\n"
    )
    dispatch = w.find("==DISPATCH 3a058")
    emit(const("DISPATCH_CTOR", "[u32; 197]", array(w.dump(dispatch, 197)),
               f".data 0x3a058..0x3a36c after the constructor (native.log:{ln(dispatch)} `==DISPATCH 3a058`)."))
    emit(services_consts(w, ""))
    refcount = w.find("==SVC refcount=")
    emit(const(
        "REFCOUNT_AFTER_GET", "u32", value_of(w.lines[refcount]),
        f"""The renderer reference count after services 0x1565 niGet3DRender
(native.log:{ln(refcount)} `==SVC refcount`); 0x1579 releases it back to 1."""))
    rec = w.find("==REC 0 ")
    emit(
        doc(f"The driver record after the constructor (native.log:{ln(rec)} `==REC 0`), 0x147 words.")
        + f"pub(super) const RECORD_AT: u32 = {hx(int(w.lines[rec].split()[2], 16))};\n"
        + f"pub(super) const RECORD: [u32; 0x147] = {array(w.dump(rec, 0x147))};\n"
    )
    nodes = w.find_all("==MODE 0 ")
    assert len(nodes) == 20
    emit(
        doc(f"The 20 mode nodes of the record (native.log:{ln(nodes[0])} `==MODE 0 k`).")
        + "pub(super) const NODES: [(u32, [u32; 0x21]); 20] = [\n"
        + "".join(f"    ({hx(int(w.lines[k].split()[3], 16))}, {array(w.dump(k, 0x21))}),\n" for k in nodes)
        + "];\n"
    )
    array_at = w.find("==MODE_ARRAY ptr=")
    services = w.find("==SVC niGetD3DVideoModeList")
    assert w.dump(array_at, 80) == w.dump(services, 80)
    emit(
        doc(f"""niGetD3DVideoModeList array (native.log:{ln(array_at)} `==MODE_ARRAY`; the same words as the
services dump of the list, :{ln(services)} `==SVC niGetD3DVideoModeList`).""")
        + f"pub(super) const MODE_ARRAY_AT: u32 = {hx(w.hexfield(array_at, 'ptr'))};\n"
        + f"pub(super) const MODE_ARRAY: [u32; 80] = {array(w.dump(array_at, 80))};\n"
    )
    emit(ctor_consts(w, ""))
    emit(globals_const(w, ""))
    for name, marker, count, what in (
        ("FORMATS", "==FORMATS", 153, ".data 0x34478, the texture-format table"),
        ("RECORD_LISTS", "==RECORD_LISTS", 2200, ".data 0x347d0..0x36a30, the technique record lists"),
        ("DESCRIPTORS", "==DESCRIPTORS", 220, ".data 0x36a30, the technique descriptors"),
        ("FILTER_ROWS", "==FILTER_ROWS", 36, ".data 0x36da0, the filter rows"),
    ):
        at = w.find(marker)
        emit(const(name, f"[u32; {count}]", array(w.dump(at, count)),
                   f"{what} (native.log:{ln(at)} `{marker}`)."))
    aligned = w.find("==ALIGNED_BLOCK_3a198 ptr=")
    raw = w.find("==ALIGNED_RAW")
    assert w.dump(raw, 0x200) == [0] * 0x200
    emit(const(
        "ALIGNED", "u32", hx(w.hexfield(aligned, "ptr")),
        f""".data 0x3a198 (native.log:{ln(aligned)} `==ALIGNED_BLOCK_3a198`); its 0x200 dwords are 0 (the dump
after :{ln(raw)} `==ALIGNED_RAW`)."""))
    emit(fpu_const(w, ""))
    emit(state_const(w, "STATE_CALLS"))
    emit(shutdown_consts(w, ""))

    # The fullscreen launch.
    fs_base, fs_views = ngi32_base(f)
    calls = deduplicated_state_calls(w)
    assert deduplicated_state_calls(f) == calls
    assert deduplicated_state_calls(f16) == calls
    cooperative = f.find("==SetCooperativeLevel hwnd=")
    display_mode = f.find("==SetDisplayMode w=")
    mode = [int(f.field(display_mode, k)) for k in ("w", "h", "bpp", "refresh")] + [
        f.hexfield(display_mode, "flags")
    ]
    emit(f"""
/// The fullscreen 800x600x32 launch (`{F}`).
pub(super) mod fullscreen {{
""")
    nested = len(out)
    emit(f"""/// Ngi32.dll base of the capture ({F}:{ln(fs_views)} `==VIEWS NGI32`).
pub(super) const BASE: u32 = {hx(fs_base)};
/// End of the image mapping (SizeOfImage {NGI32_SIZE:#x}).
pub(super) const END: u32 = {hx(fs_base + NGI32_SIZE)};

/// An image VA of this capture as the port's image at 0x10000000 has it;
/// other words unchanged.
pub(super) fn relocate(word: u32) -> u32 {{
    if (BASE..END).contains(&word) {{
        word - BASE + 0x1000_0000
    }} else {{
        word
    }}
}}

""")
    emit(const(
        "COOPERATIVE_LEVEL", "u32", hx(f.hexfield(cooperative, "flags")),
        f"""SetCooperativeLevel flags of 0x6620: DDSCL_FULLSCREEN | DDSCL_ALLOWREBOOT |
DDSCL_EXCLUSIVE | DDSCL_FPUSETUP ({F}:{ln(cooperative)} `==SetCooperativeLevel hwnd`)."""))
    emit(const(
        "DISPLAY_MODE", "[u32; 5]", "[" + ", ".join(map(str, mode)) + "]",
        f"""SetDisplayMode width, height, bpp, refresh, flags of 0x8c50
({F}:{ln(display_mode)} `==SetDisplayMode w`)."""))
    emit(services_consts(f, F))
    refcount = f.find("==SVC refcount=")
    emit(const(
        "REFCOUNT_AFTER_GET", "u32", value_of(f.lines[refcount]),
        f"""The renderer reference count after services 0x1565 niGet3DRender
({F}:{ln(refcount)} `==SVC refcount`)."""))
    emit(ctor_consts(f, F))
    emit(globals_const(f, F))
    at = f.find("==FORMATS")
    emit(const("FORMATS", "[u32; 153]", array(f.dump(at, 153)),
               f".data 0x34478, the texture-format table ({F}:{ln(at)} `==FORMATS`)."))
    emit(fpu_const(f, F))
    emit(state_const(f, "STATE_CALLS"))
    emit(shutdown_consts(f, F))
    emit("}\n")
    return "".join(out[:nested]) + nested_visibility("".join(out[nested:]))


def services_consts(log, prefix):
    p = prefix + ":" if prefix else "native.log:"
    amount = log.find("==SVC niGetD3DDriverAmount=")
    select = log.find("==SVC niSelectD3DDriver(0)=")
    caps = log.find("==SVC niGetD3DDriverCaps(0)=")
    texture = log.find("==SVC niGetMaxTextureSize(0)=")
    modes = log.find("==SVC niGetD3DVideoModeList(0)=")
    windowed = log.find("==SVC windowed=")
    index = log.find("==SVC mode_index=")
    screen = log.find("==SVC stdNewScreenSize w=")
    value = lambda k: value_of(log.lines[k])
    services = [
        str(int(value(amount))),
        hx(int(value(select), 16)),
        hx(int(value(caps), 16)),
        f"{int(value(texture), 16):#x}",
        str(log.hexfield(texture, "out")),
        str(int(value(modes))),
        hx(log.hexfield(modes, "list")),
    ]
    flags = log.hexfield(screen, "flags")
    return (
        doc(f"""services 0x1040 results for driver 0 ({p}{ln(amount)} `==SVC niGetD3DDriverAmount`,
:{ln(modes)} `==SVC niGetD3DVideoModeList`): niGetD3DDriverAmount, niSelectD3DDriver,
niGetD3DDriverCaps, niGetMaxTextureSize and its out word, niGetD3DVideoModeList count and list.""")
        + f"pub(super) const SERVICES: [u32; 7] = [{', '.join(services)}];\n"
        + doc(f"""services 0x1340 window flag ({p}{ln(windowed)} `==SVC windowed`), mode index of 0x2120
(:{ln(index)} `==SVC mode_index`) and the stdNewScreenSize arguments (:{ln(screen)} `==SVC stdNewScreenSize`).""")
        + f"pub(super) const WINDOWED: u32 = {int(value(windowed), 16)};\n"
        + f"pub(super) const MODE_INDEX: u32 = {int(value(index))};\n"
        + f"pub(super) const SCREEN: [u32; 4] = [{log.field(screen, 'w')}, {log.field(screen, 'h')}, "
        f"{log.field(screen, 'bpp')}, {flags:#x}];\n".replace(", 0x0]", ", 0]")
    )


def ctor_consts(log, prefix):
    p = prefix + ":" if prefix else "native.log:"
    at = log.find("==CTOR_DONE")
    return (
        doc(f"The renderer object after the constructor ({p}{ln(at)} `==CTOR_DONE`), 0x233 words.")
        + f"pub(super) const THIS: u32 = {hx(log.hexfield(at, 'renderer'))};\n"
        + f"pub(super) const CTOR_DONE: [u32; 0x233] = {array(log.dump(at, 0x233))};\n"
    )


def globals_const(log, prefix):
    p = prefix + ":" if prefix else "native.log:"
    at = log.find("==GLOBALS 3a460")
    return const("GLOBALS", "[u32; 17]", array(log.dump(at, 17)),
                 f".data 0x3a460..0x3a4a4 ({p}{ln(at)} `==GLOBALS`).")


def fpu_const(log, prefix):
    p = prefix + ":" if prefix else "native.log:"
    at = log.find("==CTOR_FPU")
    return const(
        "CTOR_FPU", "(u16, u32)",
        f"({log.register(at, 'fpcw'):#x}, {hx(log.register(at, 'mxcsr'))})",
        f"FPU control word and MXCSR after the constructor ({p}{ln(at)} `==CTOR_FPU`).")


def state_const(log, name):
    first = log.find("==SetRenderTarget hr=")
    last = log.find("==CTOR_DONE")
    calls = deduplicated_state_calls(log)
    if log.run == WINDOWED:
        (drop, repeats, between), = DOUBLE_REPORTS[WINDOWED]
        return (
            doc(f"""The device-state calls of 0x6940 and 0x6be0 in order, call-site breakpoints from
native.log:{ln(first)} `==SetRenderTarget` to :{ln(last)} `==CTOR_DONE`: [kind, a, b, c] with kind 1
SetTextureStageState (stage, type, value), 2 SetRenderState (state, value), 3 BeginStateBlock,
4 EndStateBlock (handle), 5 ValidateDevice (hr, passes), 6 GetRenderState
(state, answer), 7 SetRenderState of 0x6be0 (state, value), 8
GetTextureStageState (stage, type, answer). Every HRESULT was 0. The
report at :{drop} `==SB SetTextureStageState` is dropped: it repeats :{repeats} `==SB SetTextureStageState`
after a World3D DLL_THREAD_ATTACH event (:{between} `==W3D DllMain reason=2`) arrived between the
breakpoint hit and its continuation, which makes CDB report the same hit twice.""")
            + f"pub(super) const {name}: [[u32; 4]; {len(calls)}] = [\n"
            + "".join(f"    [{c[0]}, {c[1]}, {hx(c[2])}, {hx(c[3])}],\n" for c in calls)
            + "];\n"
        )
    F = FULLSCREEN + "/native.log"
    (d1, r1, _), (d2, r2, b2) = DOUBLE_REPORTS[FULLSCREEN]
    s16 = FULLSCREEN16 + "/native.log"
    return doc(f"""The device-state calls of 0x6940 and 0x6be0 ({F}:{ln(first)} `==SetRenderTarget` to
:{ln(last)} `==CTOR_DONE`), encoded as [`super::STATE_CALLS`]: the same {len(calls)} calls. Two reports are
dropped as double reports of one breakpoint hit: :{d1} `==SB SetTextureStageState` repeats
:{r1} `==SB SetTextureStageState` with no line between, and :{d2} `==SB SetTextureStageState` repeats
:{r2} `==SB SetTextureStageState` after a World3D DLL_THREAD_ATTACH (:{b2} `==W3D DllMain reason=2`), the case of the
windowed list. They are not calls: the windowed launch and the fullscreen 800x600x32 launch of
`{s16}` (the same fullscreen path; its Iron_3D.ini asks for 16 bits, but the mode list has
only 32-bit modes, so it also ran 800x600x32) report each of them once, and
their lists equal this one without the two (the generator checks both). CDB prints nothing
for thread creation and exit events (ignored by default), so the event that interrupted the
hit at :{r1} `==SB SetTextureStageState` left no line of its own.""") + f"pub(super) const {name}: &[[u32; 4]; {len(calls)}] = &super::STATE_CALLS;\n"


# ---------------------------------------------------------------- shutdown


# The kinds of the shutdown call list ([kind, a, b, c]; `Dx7::release_log` uses the same codes).
FREE = 1  # CRT _free 0x2a847 (block), called outside operator delete
DELETE = 2  # CRT operator delete 0x2a78a (block)
TEXTURE_RELEASE = 3  # 0x9160: a texture slot's Release through its vtable +0x04 (object)
DELETE_STATE_BLOCK = 4  # IDirect3DDevice7::DeleteStateBlock (device, handle, hr)
DEVICE_RELEASE = 5  # IDirect3DDevice7::Release (device, count)
DELETE_ATTACHED = 6  # IDirectDrawSurface7::DeleteAttachedSurface (surface, attached, hr)
SURFACE_RELEASE = 7  # IDirectDrawSurface7::Release (surface, count)
VERTEX_BUFFER_RELEASE = 8  # IDirect3DVertexBuffer7::Release (buffer, count)
D3D_RELEASE = 9  # IDirect3D7::Release (d3d, count)
RESTORE_DISPLAY_MODE = 10  # IDirectDraw7::RestoreDisplayMode (draw, hr)
SET_COOPERATIVE_LEVEL = 11  # IDirectDraw7::SetCooperativeLevel (window, flags, hr)
DRAW_RELEASE = 12  # IDirectDraw7::Release (draw, count)
CLIP_CURSOR_NULL = 13  # World3D DllMain 0x287d: ClipCursor(NULL)
FREE_LIBRARY = 14  # Ngi32 DllMain 0x2f43 / 0x2f59: FreeLibrary (module)
CO_UNINITIALIZE = 15  # Ngi32 DllMain 0x2f7e: CoUninitialize
# The return address of operator delete 0x2a78a's call of free (0x2a78e): a free reported from
# there is the block of the delete reported on the line before.
DELETE_FREE_RETURN = 0x2a793
# Breakpoint reports of COM Release calls (call line `<prefix> this=`, return `<prefix>_ret=`).
RELEASES = (
    ("==NGI 9160 Device Release", DEVICE_RELEASE),
    ("==NGI 9160 Z Release", SURFACE_RELEASE),
    ("==NGI 9160 BACK Release", SURFACE_RELEASE),
    ("==NGI 9160 PRIMARY Release", SURFACE_RELEASE),
    ("==NGI 9160 slot748 Release", VERTEX_BUFFER_RELEASE),
    ("==NGI 9160 obj14 Release", D3D_RELEASE),
    ("==NGI 6580 DD7 Release", DRAW_RELEASE),
)
REPORT = re.compile(r"^==NGI (free|delete) p=([0-9a-f]{8}) from=.*\(([0-9a-f]{8})\)$")


def small(v):
    """A count, handle number or HRESULT 0 in decimal, an address in hex."""
    return str(v) if v < 0x10000 else hx(v)


def shutdown_range(log):
    """From services 0x15a0 (`==SVC shutdown`) to Ngi32 DllMain's CoUninitialize."""
    start = log.find("==SVC shutdown this=")
    return start, log.find("==W32 CoUninitialize from=NGI32!", start)


def shutdown_calls(log):
    """The calls of the shutdown in order: [(line, [kind, a, b, c])]."""
    base, _ = ngi32_base(log)
    start, end = shutdown_range(log)

    def reply(k, prefix):
        r = log.find(prefix, k + 1)
        assert r < end, (log.run, ln(k), prefix)
        return r

    out = []
    for k in range(start, end):
        line = log.lines[k]
        m = REPORT.match(line)
        if m:
            block = int(m.group(2), 16)
            if m.group(1) == "free" and int(m.group(3), 16) - base == DELETE_FREE_RETURN:
                assert log.lines[k - 1].startswith(f"==NGI delete p={block:08x}"), (log.run, ln(k))
                continue
            out.append((k, [FREE if m.group(1) == "free" else DELETE, block, 0, 0]))
            continue
        m = re.match(r"^==NGI 9160 obj(74|70|6c|68) this=([0-9a-f]{8})", line)
        if m:
            out.append((k, [TEXTURE_RELEASE, int(m.group(2), 16), 0, 0]))
            continue
        if line.startswith("==NGI 9160 DeleteStateBlock left="):
            r = reply(k, "==NGI 9160 DeleteStateBlock hr=")
            call = [DELETE_STATE_BLOCK, log.hexfield(k, "dev"), log.hexfield(k, "handle"), log.hexfield(r, "hr")]
            out.append((k, call))
            continue
        if line.startswith("==NGI 9160 DeleteAttachedSurface back="):
            r = reply(k, "==NGI 9160 DeleteAttachedSurface hr=")
            call = [DELETE_ATTACHED, log.hexfield(k, "back"), log.hexfield(k, "z"), log.hexfield(r, "hr")]
            out.append((k, call))
            continue
        if line.startswith("==NGI 9160 RestoreDisplayMode this="):
            r = reply(k, "==NGI 9160 RestoreDisplayMode hr=")
            out.append((k, [RESTORE_DISPLAY_MODE, log.hexfield(k, "this"), log.hexfield(r, "hr"), 0]))
            continue
        if line.startswith("==NGI 9160 SetCooperativeLevel hwnd="):
            r = reply(k, "==NGI 9160 SetCooperativeLevel hr=")
            call = [SET_COOPERATIVE_LEVEL, log.hexfield(k, "hwnd"), log.hexfield(k, "flags"), log.hexfield(r, "hr")]
            out.append((k, call))
            continue
        released = [kind for prefix, kind in RELEASES if line.startswith(prefix + " this=")]
        if released:
            prefix = line.split(" this=")[0]
            r = reply(k, prefix + "_ret=")
            out.append((k, [released[0], log.hexfield(k, "this"), int(value_of(log.lines[r])), 0]))
            continue
        if line == "==W3D DllMain ClipCursor(NULL) process_detach":
            out.append((k, [CLIP_CURSOR_NULL, 0, 0, 0]))
        elif line.startswith("==NGI DETACH FreeLibrary("):
            out.append((k, [FREE_LIBRARY, int(line.split("(")[1].split(")")[0], 16), 0, 0]))
        elif line == "==NGI DETACH CoUninitialize":
            out.append((k, [CO_UNINITIALIZE, 0, 0, 0]))
    # World3D 0x142ac released its renderer; the loop 0x142c5 found none.
    assert not log.find_all("==W3D loop_release", start, end), log.run
    return out


def frame_made(log, calls):
    """Indices of the shutdown calls on objects the renderer did not hold after the
    constructor (`==CTOR_DONE` word 0): made by the frames between startup and exit.
    Returns [(index, reason line)]."""
    start, end = shutdown_range(log)
    ctor_at = log.find("==CTOR_DONE")
    this = log.hexfield(ctor_at, "renderer")
    ctor = log.dump(ctor_at, 0x233)
    lines = [k for k, _ in calls]
    made = {}
    for offset in (0x898, 0x8a0):
        assert ctor[offset // 4] == 0, (log.run, offset)
        k = log.find(f"==NGI 6580 free(raw {offset:x})=", start)
        raw = int(value_of(log.lines[k]), 16)
        index = next(i for i, (at, c) in enumerate(calls) if at > k and c == [FREE, raw, 0, 0])
        made[index] = k
    for i, (k, call) in enumerate(calls):
        if call[0] == TEXTURE_RELEASE:
            offset = int(re.match(r"^==NGI 9160 obj([0-9a-f]+) ", log.lines[k]).group(1), 16)
            assert ctor[offset // 4] == 0, (log.run, offset)
            # The object's Release 0x10120 and the destructors it reaches: every call up to
            # the next 0x9160 report.
            stop = next(j for j in range(k + 1, end) if log.lines[j].startswith("==NGI 9160 "))
            for j, at in enumerate(lines):
                if k <= at < stop:
                    made[j] = k
        elif call[0] == VERTEX_BUFFER_RELEASE:
            offset = log.hexfield(k, "slot") - this
            assert (offset - 0x748) % 0x1C == 0 and ctor[offset // 4] == 0, (log.run, offset)
            made[i] = k
    return sorted(made.items())


def dump_after(log, at, address, count):
    """The `dd` dump of `address` printed after line `at`."""
    k = log.find(f"{address:08x}  ", at)
    return log.dump(k - 1, count)


def shutdown_consts(log, prefix):
    p = prefix + ":" if prefix else "native.log:"
    base, _ = ngi32_base(log)
    start, end = shutdown_range(log)
    calls = shutdown_calls(log)
    made = frame_made(log, calls)
    screen = log.find("==W3D stdNewScreenSize w=0 ", start)
    held = log.find("==W3D held_refcount=", screen)
    released = log.find("==NGI Release_ret=", screen)
    detach = log.find("==DLLMAIN reason=0", start)
    co = log.find("==NGI DETACH CoUninitialize", detach)
    text = doc(f"""The calls of the shutdown in order ({p}{ln(start)} `==SVC shutdown` to :{ln(end)}
`==W32 CoUninitialize from=NGI32`): services 0x15a0, World3D stdNewScreenSize 0x142a0 with
argument 6 = 0 (:{ln(screen)} `==W3D stdNewScreenSize`), its Release 0x7d80 of the renderer, the
World3D DllMain detach and the Ngi32 DllMain detach (:{ln(detach)} `==DLLMAIN reason=0`), as
[kind, a, b, c]: 1 _free (block, outside operator delete), 2 operator delete (block), 3 the
Release of a texture slot of 0x9160 (object), 4 DeleteStateBlock (device, handle, hr), 5
IDirect3DDevice7::Release (device, count), 6 DeleteAttachedSurface (surface, attached, hr), 7
IDirectDrawSurface7::Release (surface, count), 8 IDirect3DVertexBuffer7::Release (buffer,
count), 9 IDirect3D7::Release (d3d, count), 10 RestoreDisplayMode (draw, hr), 11
SetCooperativeLevel (window, flags, hr), 12 IDirectDraw7::Release (draw, count), 13 World3D
DllMain 0x287d ClipCursor(NULL), 14 FreeLibrary (module), 15 CoUninitialize. A free reported
from operator delete (return address {DELETE_FREE_RETURN:#x}) is the delete on the line before
and is not listed. The World3D loop 0x142c5 found no renderer (no loop_release report).""")
    out = (
        text
        + f"pub(super) const SHUTDOWN_CALLS: [[u32; 4]; {len(calls)}] = [\n"
        + "".join(f"    [{', '.join(small(v) for v in c)}],\n" for _, c in calls)
        + "];\n"
    )
    reasons = ", ".join(
        f"{i} ({p if n == 0 else ':'}{ln(k)} `{' '.join(log.lines[k].split()[:3])}`)"
        for n, (i, k) in enumerate(made)
    )
    out += doc(f"""Indices into [`SHUTDOWN_CALLS`] of the calls on objects that the renderer did not
hold after the constructor (their words are 0 in `CTOR_DONE`): the two aligned blocks +0x898 /
+0x8a0, the texture slot of 0x9160 with the deletes of its Release chain, and the vertex buffer
of the +0x748 table. The frames between the startup and the exit made them; a shutdown right
after the startup makes none of these calls. Index (line of the report that ties it to its
slot): {reasons}.""") + f"pub(super) const FRAME_MADE: [usize; {len(made)}] = [{', '.join(str(i) for i, _ in made)}];\n"
    ret = log.lines[released]
    out += const(
        "SHUTDOWN_RELEASE", "[u32; 3]",
        f"[{int(value_of(log.lines[held]))}, {int(ret.split('Release_ret=')[1].split()[0])}, {small(log.hexfield(released, 'singleton'))}]",
        f"""The renderer reference count World3D 0x142b8 releases ({p}{ln(held)} `==W3D held_refcount`),
the count Release 0x7d80 returns and the singleton .data 0x3a460 after it (:{ln(released)}
`==NGI Release_ret`).""")
    out += const(
        "DETACH_GLOBALS", "[u32; 17]", array(dump_after(log, co, base + 0x3a460, 17)),
        f""".data 0x3a460..0x3a4a4 before DllMain's CoUninitialize 0x2f7e ({p}{ln(co)} `==NGI DETACH CoUninitialize`).""")
    out += const(
        "DETACH_DATA", "[u32; 16]", array(dump_after(log, co, base + 0x3a158, 16)),
        f""".data 0x3a158..0x3a198 at the same point ({p}{ln(co)} `==NGI DETACH CoUninitialize`).""")
    out += const(
        "DETACH_PROCS", "[u32; 8]", array(dump_after(log, co, base + 0x3a36c, 8)),
        f""".data 0x3a36c..0x3a38c at the same point ({p}{ln(co)} `==NGI DETACH CoUninitialize`).""")
    return out


# ---------------------------------------------------------------- main


def main():
    args = [a for a in sys.argv[1:] if a != "--check"]
    check = "--check" in sys.argv[1:]
    folder = pathlib.Path(args[0]) if args else ROOT / "target/oracle" / BATCH_NAME
    w = Log(folder, WINDOWED)
    f = Log(folder, FULLSCREEN)
    f16 = Log(folder, FULLSCREEN16)
    outputs = {
        FFI / "dx7_profile.rs": rustfmt(profile(w, f)),
        FFI / "dx7_launch.rs": rustfmt(launch(w, f, f16)),
    }
    differ = False
    for path, text in outputs.items():
        current = path.read_text(encoding="utf-8").replace("\r\n", "\n") if path.exists() else None
        if current == text:
            print(f"same     {path.relative_to(ROOT)}")
            continue
        differ = True
        if check:
            print(f"DIFFERS  {path.relative_to(ROOT)}")
        else:
            path.write_text(text, encoding="utf-8", newline="\n")
            print(f"written  {path.relative_to(ROOT)}")
    return 1 if check and differ else 0


if __name__ == "__main__":
    sys.exit(main())
