// Recording semantics of Direct3D 7 state blocks on this machine's runtime (Ngi32 0x6940,
// open question I6): do SetRenderState / SetTextureStageState calls made between
// BeginStateBlock and EndStateBlock change the current device state?
//
// The device is built the way Ngi32 builds its windowed one: DirectDrawCreateEx(NULL),
// SetCooperativeLevel(DDSCL_NORMAL | DDSCL_FPUSETUP) (0x6620), a primary surface with a
// clipper, an 800x600 OFFSCREENPLAIN | 3DDEVICE back buffer (0x8c50), a Z buffer from
// EnumZBufferFormats matching the back buffer depth, attached to the back buffer (0x9010),
// and CreateDevice (0x8e70). TnLHal is the device the game picked (launch capture DEVGUID
// f5049e78-...); HAL and RGB are probed as well.
//
// Every probe prints one line per experiment; X is one render state or texture stage state,
// a and b two valid values:
//   E1  Set X=a; Begin; Set X=b; End(h); Get X              -> a: recorded only, b: applied
//       then Apply(h); Get X                                -> b
//   E2  Set X=a; Begin; Set X=b; Get X (inside); End(h); Get X
//   E3  Set X=a; Begin; Set X=a; End(h); Set X=b; Apply(h); Get X
//                                                           -> a: a redundant Set is recorded
//   E4  Set X=b; Begin; Set X=b; End(h); Set X=a; Apply(h); Get X  (the 0x6940 pattern) -> b
//   E5  Set X=a; Begin; Set X=b; End(h); Set X=a; Capture(h); Set X=b; Apply(h); Get X
//                                                           -> a: Capture refreshes the block
// Get fills the out value with 0xdeadbeef first, so an untouched out value is visible.
//
// Build: tools/oracle/stateblock/Build.ps1 (32-bit, MSVC). Run from a console in front:
//   target\oracle\stateblock.exe [tnl] [hal] [rgb] > target\oracle\stateblock.txt

#define WIN32_LEAN_AND_MEAN
#pragma warning(push, 0)
#include <windows.h>
#include <ddraw.h>
#include <d3d.h>
#pragma warning(pop)

#include <cstdio>
#include <cstring>

#pragma comment(lib, "ddraw.lib")
#pragma comment(lib, "dxguid.lib")
#pragma comment(lib, "user32.lib")

namespace {

constexpr DWORD kWidth = 800;
constexpr DWORD kHeight = 600;
constexpr DWORD kUnset = 0xdeadbeef;

struct Probe {
    bool stage;  // false: render state, true: texture stage state
    DWORD index; // texture stage
    DWORD type;
    DWORD a;
    DWORD b;
    const char* name;
};

const Probe kProbes[] = {
    {false, 0, D3DRENDERSTATE_ALPHABLENDENABLE, FALSE, TRUE, "ALPHABLENDENABLE"},
    {false, 0, D3DRENDERSTATE_SRCBLEND, D3DBLEND_ONE, D3DBLEND_SRCALPHA, "SRCBLEND"},
    {false, 0, D3DRENDERSTATE_DESTBLEND, D3DBLEND_ZERO, D3DBLEND_INVSRCALPHA, "DESTBLEND"},
    {false, 0, D3DRENDERSTATE_CULLMODE, D3DCULL_NONE, D3DCULL_CCW, "CULLMODE"},
    {false, 0, D3DRENDERSTATE_ZWRITEENABLE, TRUE, FALSE, "ZWRITEENABLE"},
    {false, 0, D3DRENDERSTATE_ALPHATESTENABLE, FALSE, TRUE, "ALPHATESTENABLE"},
    {false, 0, D3DRENDERSTATE_FOGENABLE, FALSE, TRUE, "FOGENABLE"},
    {false, 0, D3DRENDERSTATE_TEXTUREFACTOR, 0xffffffff, 0x80402010, "TEXTUREFACTOR"},
    {true, 0, D3DTSS_COLOROP, D3DTOP_MODULATE, D3DTOP_SELECTARG1, "COLOROP"},
    {true, 0, D3DTSS_ALPHAOP, D3DTOP_SELECTARG1, D3DTOP_MODULATE, "ALPHAOP"},
    {true, 1, D3DTSS_COLOROP, D3DTOP_DISABLE, D3DTOP_MODULATE, "COLOROP"},
    {true, 0, D3DTSS_MAGFILTER, D3DTFG_LINEAR, D3DTFG_POINT, "MAGFILTER"},
    {true, 0, D3DTSS_ADDRESSU, D3DTADDRESS_WRAP, D3DTADDRESS_CLAMP, "ADDRESSU"},
    {true, 1, D3DTSS_TEXCOORDINDEX, 0, 1, "TEXCOORDINDEX"},
};

struct DeviceKind {
    const char* name;
    const GUID* guid;
    bool systemMemory;
};

const DeviceKind kKinds[] = {
    {"tnl", &IID_IDirect3DTnLHalDevice, false},
    {"hal", &IID_IDirect3DHALDevice, false},
    {"rgb", &IID_IDirect3DRGBDevice, true},
};

template <typename T> void release(T*& object)
{
    if (object) {
        object->Release();
        object = nullptr;
    }
}

struct Device {
    IDirectDraw7* draw = nullptr;
    IDirectDrawSurface7* primary = nullptr;
    IDirectDrawClipper* clipper = nullptr;
    IDirectDrawSurface7* back = nullptr;
    IDirectDrawSurface7* depth = nullptr;
    IDirect3D7* direct3d = nullptr;
    IDirect3DDevice7* device = nullptr;

    ~Device()
    {
        release(device);
        if (back && depth) back->DeleteAttachedSurface(0, depth);
        release(depth);
        release(back);
        release(direct3d);
        release(clipper);
        release(primary);
        release(draw);
    }
};

struct DepthSearch {
    DWORD bits;
    bool found;
    DDPIXELFORMAT format;
};

HRESULT CALLBACK depthFormat(LPDDPIXELFORMAT format, LPVOID context)
{
    auto* search = static_cast<DepthSearch*>(context);
    std::printf("ZFORMAT flags=%08lx bits=%lu zmask=%08lx stencil=%08lx\n", format->dwFlags,
        format->dwZBufferBitDepth, format->dwZBitMask, format->dwStencilBitDepth);
    if ((format->dwFlags & DDPF_ZBUFFER) && format->dwZBufferBitDepth == search->bits && !search->found) {
        search->format = *format;
        search->found = true;
    }
    return D3DENUMRET_OK;
}

bool check(const char* what, HRESULT result)
{
    std::printf("%s hr=%08lx\n", what, static_cast<unsigned long>(result));
    return SUCCEEDED(result);
}

bool create(Device& d, HWND window, const DeviceKind& kind)
{
    if (!check("DirectDrawCreateEx",
            DirectDrawCreateEx(nullptr, reinterpret_cast<void**>(&d.draw), IID_IDirectDraw7, nullptr))) {
        return false;
    }
    DDDEVICEIDENTIFIER2 identifier = {};
    if (check("GetDeviceIdentifier", d.draw->GetDeviceIdentifier(&identifier, 0))) {
        std::printf("IDENTIFIER vendor=%04lx device=%04lx subsys=%08lx revision=%08lx version=%08lx.%08lx "
                    "driver=%s description=%s\n",
            identifier.dwVendorId, identifier.dwDeviceId, identifier.dwSubSysId, identifier.dwRevision,
            static_cast<unsigned long>(identifier.liDriverVersion.HighPart),
            static_cast<unsigned long>(identifier.liDriverVersion.LowPart), identifier.szDriver,
            identifier.szDescription);
    }
    if (!check("SetCooperativeLevel", d.draw->SetCooperativeLevel(window, DDSCL_NORMAL | DDSCL_FPUSETUP))) {
        return false;
    }
    DDSURFACEDESC2 desc = {};
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS;
    desc.ddsCaps.dwCaps = DDSCAPS_PRIMARYSURFACE;
    if (!check("CreateSurface primary", d.draw->CreateSurface(&desc, &d.primary, nullptr))) return false;
    if (!check("CreateClipper", d.draw->CreateClipper(0, &d.clipper, nullptr))) return false;
    if (!check("SetHWnd", d.clipper->SetHWnd(0, window))) return false;
    if (!check("SetClipper", d.primary->SetClipper(d.clipper))) return false;

    desc = {};
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT;
    desc.dwWidth = kWidth;
    desc.dwHeight = kHeight;
    desc.ddsCaps.dwCaps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_3DDEVICE |
        (kind.systemMemory ? DDSCAPS_SYSTEMMEMORY : 0);
    if (!check("CreateSurface back", d.draw->CreateSurface(&desc, &d.back, nullptr))) return false;
    desc = {};
    desc.dwSize = sizeof(desc);
    if (!check("GetSurfaceDesc back", d.back->GetSurfaceDesc(&desc))) return false;
    std::printf("BACK bits=%lu caps=%08lx\n", desc.ddpfPixelFormat.dwRGBBitCount, desc.ddsCaps.dwCaps);

    if (!check("QueryInterface IDirect3D7",
            d.draw->QueryInterface(IID_IDirect3D7, reinterpret_cast<void**>(&d.direct3d)))) {
        return false;
    }
    DepthSearch search = {desc.ddpfPixelFormat.dwRGBBitCount, false, {}};
    check("EnumZBufferFormats", d.direct3d->EnumZBufferFormats(*kind.guid, depthFormat, &search));
    if (!search.found) {
        std::printf("No Z format of %lu bits\n", search.bits);
        return false;
    }
    desc = {};
    desc.dwSize = sizeof(desc);
    desc.dwFlags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    desc.dwWidth = kWidth;
    desc.dwHeight = kHeight;
    desc.ddsCaps.dwCaps = DDSCAPS_ZBUFFER | (kind.systemMemory ? DDSCAPS_SYSTEMMEMORY : DDSCAPS_VIDEOMEMORY);
    desc.ddpfPixelFormat = search.format;
    if (!check("CreateSurface Z", d.draw->CreateSurface(&desc, &d.depth, nullptr))) return false;
    if (!check("AddAttachedSurface", d.back->AddAttachedSurface(d.depth))) return false;
    return check("CreateDevice", d.direct3d->CreateDevice(*kind.guid, d.back, &d.device));
}

HRESULT set(IDirect3DDevice7* device, const Probe& probe, DWORD value)
{
    return probe.stage
        ? device->SetTextureStageState(probe.index, static_cast<D3DTEXTURESTAGESTATETYPE>(probe.type), value)
        : device->SetRenderState(static_cast<D3DRENDERSTATETYPE>(probe.type), value);
}

struct Read {
    HRESULT result;
    DWORD value;
};

Read get(IDirect3DDevice7* device, const Probe& probe)
{
    Read read = {S_OK, kUnset};
    read.result = probe.stage
        ? device->GetTextureStageState(probe.index, static_cast<D3DTEXTURESTAGESTATETYPE>(probe.type), &read.value)
        : device->GetRenderState(static_cast<D3DRENDERSTATETYPE>(probe.type), &read.value);
    return read;
}

const char* verdict(const Probe& probe, DWORD value, const char* ifA, const char* ifB)
{
    if (value == probe.a) return ifA;
    if (value == probe.b) return ifB;
    return "OTHER";
}

// One experiment's log: every HRESULT and read, in call order.
struct Line {
    char text[640];
    size_t used;

    void add(const char* label, HRESULT result)
    {
        used += static_cast<size_t>(std::snprintf(text + used, sizeof(text) - used, " %s=%08lx", label,
            static_cast<unsigned long>(result)));
    }

    void add(const char* label, Read read)
    {
        used += static_cast<size_t>(std::snprintf(text + used, sizeof(text) - used, " %s=%08lx/%08lx", label,
            static_cast<unsigned long>(read.result), read.value));
    }
};

void header(Line& line, const char* kind, const Probe& probe, const char* experiment)
{
    line.used = static_cast<size_t>(std::snprintf(line.text, sizeof(line.text), "%s %s %s %s[%lu] %lu a=%08lx b=%08lx",
        kind, experiment, probe.stage ? "TSS" : "RS", probe.name, probe.index, probe.type, probe.a, probe.b));
}

void endBlock(IDirect3DDevice7* device, Line& line, DWORD& block)
{
    block = 0;
    line.add("end", device->EndStateBlock(&block));
    line.used += static_cast<size_t>(
        std::snprintf(line.text + line.used, sizeof(line.text) - line.used, " handle=%08lx", block));
}

void deleteBlock(IDirect3DDevice7* device, Line& line, DWORD block)
{
    if (block) line.add("delete", device->DeleteStateBlock(block));
}

void probe(IDirect3DDevice7* device, const char* kind, const Probe& p)
{
    DWORD block;
    Line line;

    header(line, kind, p, "E1");
    line.add("set_a", set(device, p, p.a));
    line.add("begin", device->BeginStateBlock());
    line.add("set_b", set(device, p, p.b));
    endBlock(device, line, block);
    Read after = get(device, p);
    line.add("get_after_end", after);
    if (block) line.add("apply", device->ApplyStateBlock(block));
    line.add("get_after_apply", get(device, p));
    deleteBlock(device, line, block);
    std::printf("%s verdict=%s\n", line.text, verdict(p, after.value, "RECORD_ONLY", "APPLIED"));

    header(line, kind, p, "E2");
    line.add("set_a", set(device, p, p.a));
    line.add("begin", device->BeginStateBlock());
    line.add("set_b", set(device, p, p.b));
    Read inside = get(device, p);
    line.add("get_inside", inside);
    endBlock(device, line, block);
    line.add("get_after_end", get(device, p));
    deleteBlock(device, line, block);
    std::printf("%s verdict=%s\n", line.text, verdict(p, inside.value, "INSIDE_OLD", "INSIDE_NEW"));

    header(line, kind, p, "E3");
    line.add("set_a", set(device, p, p.a));
    line.add("begin", device->BeginStateBlock());
    line.add("set_a", set(device, p, p.a));
    endBlock(device, line, block);
    line.add("set_b", set(device, p, p.b));
    if (block) line.add("apply", device->ApplyStateBlock(block));
    Read redundant = get(device, p);
    line.add("get_after_apply", redundant);
    deleteBlock(device, line, block);
    std::printf("%s verdict=%s\n", line.text, verdict(p, redundant.value, "REDUNDANT_RECORDED", "REDUNDANT_DROPPED"));

    header(line, kind, p, "E4");
    line.add("set_b", set(device, p, p.b));
    line.add("begin", device->BeginStateBlock());
    line.add("set_b", set(device, p, p.b));
    endBlock(device, line, block);
    line.add("set_a", set(device, p, p.a));
    if (block) line.add("apply", device->ApplyStateBlock(block));
    Read pattern = get(device, p);
    line.add("get_after_apply", pattern);
    deleteBlock(device, line, block);
    std::printf("%s verdict=%s\n", line.text, verdict(p, pattern.value, "BLOCK_EMPTY", "BLOCK_HOLDS_B"));

    header(line, kind, p, "E5");
    line.add("set_a", set(device, p, p.a));
    line.add("begin", device->BeginStateBlock());
    line.add("set_b", set(device, p, p.b));
    endBlock(device, line, block);
    line.add("set_a", set(device, p, p.a));
    if (block) line.add("capture", device->CaptureStateBlock(block));
    line.add("set_b", set(device, p, p.b));
    if (block) line.add("apply", device->ApplyStateBlock(block));
    Read captured = get(device, p);
    line.add("get_after_apply", captured);
    deleteBlock(device, line, block);
    std::printf("%s verdict=%s\n", line.text, verdict(p, captured.value, "CAPTURE_REFRESHES", "CAPTURE_KEEPS"));
}

LRESULT CALLBACK windowProc(HWND window, UINT message, WPARAM wParam, LPARAM lParam)
{
    return DefWindowProcA(window, message, wParam, lParam);
}

HWND createWindow(HINSTANCE instance)
{
    WNDCLASSA type = {};
    type.lpfnWndProc = windowProc;
    type.hInstance = instance;
    type.hCursor = LoadCursor(nullptr, IDC_ARROW);
    type.lpszClassName = "FParkanStateBlock";
    if (!RegisterClassA(&type)) return nullptr;
    RECT frame = {0, 0, static_cast<LONG>(kWidth), static_cast<LONG>(kHeight)};
    AdjustWindowRect(&frame, WS_OVERLAPPEDWINDOW, FALSE);
    HWND window = CreateWindowExA(0, type.lpszClassName, "FParkan D3D7 state blocks", WS_OVERLAPPEDWINDOW,
        CW_USEDEFAULT, CW_USEDEFAULT, frame.right - frame.left, frame.bottom - frame.top, nullptr, nullptr,
        instance, nullptr);
    if (window) {
        ShowWindow(window, SW_SHOWNORMAL);
        UpdateWindow(window);
    }
    return window;
}

void pump()
{
    MSG message;
    while (PeekMessageA(&message, nullptr, 0, 0, PM_REMOVE)) {
        TranslateMessage(&message);
        DispatchMessageA(&message);
    }
}

} // namespace

int main(int argc, char** argv)
{
    HWND window = createWindow(GetModuleHandleA(nullptr));
    if (!window) {
        std::printf("CreateWindowExA failed: %lu\n", GetLastError());
        return 2;
    }
    pump();
    int failures = 0;
    for (const DeviceKind& kind : kKinds) {
        bool wanted = argc < 2;
        for (int i = 1; i < argc; ++i) wanted = wanted || std::strcmp(argv[i], kind.name) == 0;
        if (!wanted) continue;
        std::printf("DEVICE %s\n", kind.name);
        Device device;
        if (!create(device, window, kind)) {
            std::printf("DEVICE %s unavailable\n", kind.name);
            ++failures;
            continue;
        }
        for (const Probe& p : kProbes) {
            probe(device.device, kind.name, p);
            pump();
        }
    }
    DestroyWindow(window);
    std::printf("DONE failures=%d\n", failures);
    return failures ? 1 : 0;
}
