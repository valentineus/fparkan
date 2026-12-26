#include <windows.h>

#include <array>
#include <cstddef>
#include <csetjmp>
#include <cstdint>
#include <cstdlib>
#include <cstring>

// Export an undecorated name for GetProcAddress on x86.
#pragma comment(linker, "/export:InvokeX87=_InvokeX87")

namespace {

uint16_t readControlWord()
{
    uint16_t control;
    __asm fnstcw control
    return control;
}

uint32_t sincos(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = void (__stdcall *)(uint64_t, void*);
    uint64_t input;
    std::memcpy(&input, packet, sizeof(input));
    reinterpret_cast<Entry>(entry)(input, packet + 8);

    uint16_t status;
    __asm fnstsw status
    control = readControlWord();
    std::memcpy(packet + 16, &status, sizeof(status));
    return 0;
}

uint32_t ftol(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    uint32_t lowWord;
    uint32_t highWord;
    uint16_t postCallControl;
    __asm {
        mov ecx, packet
        fld tbyte ptr [ecx]
        call entry
        fnstcw postCallControl
        mov lowWord, eax
        mov highWord, edx
    }
    control = postCallControl;
    std::memcpy(packet + 10, &lowWord, sizeof(lowWord));
    std::memcpy(packet + 14, &highWord, sizeof(highWord));
    return lowWord;
}

uint32_t roundToGlobal(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    uint64_t initial;
    std::memcpy(&initial, memory, sizeof(initial));
    std::memcpy(memory, packet + 10, sizeof(initial));

    uint32_t result;
    uint16_t postCallControl;
    __asm {
        mov ecx, packet
        fld tbyte ptr [ecx]
        call entry
        fnstcw postCallControl
        mov result, eax
    }
    control = postCallControl;
    std::memcpy(packet + 10, memory, sizeof(initial));
    std::memcpy(memory, &initial, sizeof(initial));
    return result;
}

uint32_t uintpair(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = void (__thiscall *)(void*, uint32_t, uint32_t);
    uint32_t input[2];
    std::memcpy(input, packet, sizeof(input));
    reinterpret_cast<Entry>(entry)(packet + 8, input[0], input[1]);
    control = readControlWord();
    return 0;
}

template<size_t Bytes>
uint32_t global(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    using Entry = void (__cdecl *)();
    BYTE initial[Bytes];
    std::memcpy(initial, memory, sizeof(initial));
    std::memcpy(memory, packet, sizeof(initial));
    reinterpret_cast<Entry>(entry)();
    control = readControlWord();
    std::memcpy(packet, memory, sizeof(initial));
    std::memcpy(memory, initial, sizeof(initial));
    return 0;
}

uint32_t __stdcall queryAngles(void* self, uint32_t tag, void** out)
{
    if (tag != 2) {
        std::abort();
    }
    *out = static_cast<BYTE*>(self) + 4;
    return 0;
}

uint32_t angles(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = void (__stdcall *)(void*, void*, void*, void*);
    uint32_t input[3];
    std::memcpy(input, packet, sizeof(input));
    decltype(&queryAngles) table[9] = {};
    table[8] = queryAngles;
    uint32_t object[11] = {
        0, reinterpret_cast<uint32_t>(table),
        input[0], 0, 0, 0, input[1], 0, 0, 0, input[2]
    };
    reinterpret_cast<Entry>(entry)(object, packet + 12, packet + 16, packet + 20);
    control = readControlWord();
    return 0;
}

uint32_t dimensions(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = void* (__thiscall *)(void*, int32_t, int32_t, uint32_t);
    struct {
        int32_t width;
        int32_t height;
        uint32_t flags;
    } input;
    std::memcpy(&input, packet, sizeof(input));
    void* destination = packet + 12;
    void* result = reinterpret_cast<Entry>(entry)(destination, input.width, input.height, input.flags);
    control = readControlWord();
    return result == destination ? 1u : 0u;
}

// The packet starts with the two-word context, x, y and a status slot.
// The x86 address calculation discards the top bit of count at stride 12.
bool validPolygon(const BYTE* packet, uint32_t length, bool twoTables)
{
    if (length < 20 || (length - 20) % 12 != 0) {
        return false;
    }
    uint32_t header[4];
    std::memcpy(header, packet, sizeof(header));
    const uint32_t total = (length - 20) / 12;
    const uint32_t first = header[0] & 0x7fffffffu;
    if (header[1] != 20 || first > total) {
        return false;
    }
    if (!twoTables) {
        return header[0] != 0x80000000u && first == total;
    }
    return header[3] == 20 + 12 * first && header[2] != 0x80000000u
        && (header[2] & 0x7fffffffu) == total - first;
}

void rebase(BYTE* field, uint32_t delta)
{
    uint32_t address;
    std::memcpy(&address, field, sizeof(address));
    address += delta;
    std::memcpy(field, &address, sizeof(address));
}

uint32_t polygon(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = uint32_t (__thiscall *)(void*, uint32_t, uint32_t);
    uint32_t point[2];
    std::memcpy(point, packet + 8, sizeof(point));
    const uint32_t base = reinterpret_cast<uint32_t>(packet);
    rebase(packet + 4, base);
    uint32_t result = reinterpret_cast<Entry>(entry)(packet, point[0], point[1]);
    uint16_t status;
    __asm fnstsw status
    control = readControlWord();
    std::memcpy(packet + 16, &status, sizeof(status));
    rebase(packet + 4, 0u - base);
    return result;
}

uint32_t vertices(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    using Entry = uint32_t (__fastcall *)(void*, void*);
    const uint32_t base = reinterpret_cast<uint32_t>(packet);
    rebase(packet + 4, base);
    rebase(packet + 12, base);
    uint32_t result = reinterpret_cast<Entry>(entry)(packet, packet + 8);
    uint16_t status;
    __asm fnstsw status
    control = readControlWord();
    std::memcpy(packet + 16, &status, sizeof(status));
    rebase(packet + 4, 0u - base);
    rebase(packet + 12, 0u - base);
    return result;
}

// MSVC __allmul consumes two QWORDs and pops all four stack words.
uint32_t allmul(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    uint32_t result;
    __asm {
        mov ecx, packet
        push dword ptr [ecx+12]
        push dword ptr [ecx+8]
        push dword ptr [ecx+4]
        push dword ptr [ecx]
        call entry
        mov result, eax
        mov ecx, packet
        mov [ecx+16], eax
        mov [ecx+20], edx
    }
    control = readControlWord();
    return result;
}

// __allshl changes CL only on the path for shifts from 32 to 63.
uint32_t allshl(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    uint32_t result;
    __asm {
        mov ecx, packet
        mov eax, [ecx]
        mov edx, [ecx+4]
        mov ecx, [ecx+8]
        call entry
        mov result, eax
        mov eax, packet
        mov [eax+12], edx
        mov [eax+16], ecx
    }
    control = readControlWord();
    return result;
}

uint32_t exp2stack(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    __asm {
        mov edx, packet
        fld tbyte ptr [edx]
        call entry
        mov edx, packet
        fnstsw word ptr [edx+20]
        fstp tbyte ptr [edx+10]
    }
    control = readControlWord();
    return 0;
}

// The range branch pops the inner return address and returns to the
// caller's caller. Both continuations restore the same saved EBP.
__declspec(naked) uint32_t __cdecl exponentPart(void*, BYTE*)
{
    __asm {
        push esi
        push edi
        push ebp
        mov esi, [esp+20]
        mov edi, [esp+16]
        lea ebp, [esi+200]
        fld tbyte ptr [esi]
        mov ch, [esi+10]
        mov edx, [esi+12]
        call inner
        mov eax, 1
        jmp capture
    inner:
        call edi
        add esp, 4
        xor eax, eax
    capture:
        pop ebp
        mov [esi+12], edx
        fnstsw word ptr [esi+36]
        fstp tbyte ptr [esi+16]
        test byte ptr [esi+37], 8
        jnz done
        fstp tbyte ptr [esi+26]
    done:
        pop edi
        pop esi
        ret
    }
}

// RET 4 routines returning a live ST(0). ArealMap 0x1ba60 ignores the argument.
uint32_t bunary(void* entry, BYTE*, BYTE* packet, uint16_t& control)
{
    __asm {
        mov edx, packet
        push dword ptr [edx]
        call entry
        mov edx, packet
        fnstsw word ptr [edx+14]
        fstp tbyte ptr [edx+4]
    }
    control = readControlWord();
    return 0;
}

struct Adapter {
    uint32_t (*call)(void* entry, BYTE* memory, BYTE* packet, uint16_t& control);
    uint32_t packetLength;
    uint32_t memoryLength;
};

// Keep the indices and standalone adapter ABIs in sync with X87Abi in InvokeOriginal.ps1.
constexpr Adapter adapters[] = {
    {sincos, 18, 0},
    {ftol, 18, 0},
    {roundToGlobal, 18, 8},
    {uintpair, 20, 0},
    {global<4>, 4, 4},
    {angles, 24, 0},
    {dimensions, 36, 0},
    {polygon, 0, 0},
    {vertices, 0, 0},
    {allmul, 24, 0},
    {allshl, 20, 0},
    {exp2stack, 22, 0},
};
constexpr uint32_t worldClockAbi = _countof(adapters);
constexpr uint32_t joyRangeAbi = worldClockAbi + 1;
constexpr uint32_t joyPeekAbi = joyRangeAbi + 1;
constexpr uint32_t launcherAbi = joyPeekAbi + 1;
constexpr uint32_t controlSettingsAbi = launcherAbi + 1;
constexpr uint32_t effectSettingsAbi = controlSettingsAbi + 1;
constexpr uint32_t netDialogAbi = effectSettingsAbi + 1;
constexpr uint32_t fxEpochAbi = netDialogAbi + 1;
constexpr uint32_t fxRestartAbi = fxEpochAbi + 1;
constexpr uint32_t controlDevicesAbi = fxRestartAbi + 1;
constexpr uint32_t frndAbi = controlDevicesAbi + 1;
constexpr uint32_t controlWordAbi = frndAbi + 1;
constexpr uint32_t materialAbi = controlWordAbi + 1;
constexpr uint32_t satelliteAbi = materialAbi + 1;
constexpr uint32_t commandLinkAbi = satelliteAbi + 1;
constexpr uint32_t nresAbi = commandLinkAbi + 1;
constexpr uint32_t rsliAbi = nresAbi + 1;
constexpr uint32_t cameraAbi = rsliAbi + 1;
constexpr uint32_t behaviorTimerAbi = cameraAbi + 1;
constexpr uint32_t behaviorProfileAbi = behaviorTimerAbi + 1;
constexpr uint32_t controlResourceAbi = behaviorProfileAbi + 1;
constexpr uint32_t fxRngAbi = controlResourceAbi + 1;
constexpr uint32_t segmentPlaneAbi = fxRngAbi + 1;
constexpr uint32_t aniVectorAbi = segmentPlaneAbi + 1;
constexpr uint32_t aniScaleAbi = aniVectorAbi + 1;
constexpr uint32_t aniPlaneAbi = aniScaleAbi + 1;
constexpr uint32_t pointPolyAbi = aniPlaneAbi + 1;
constexpr uint32_t aniTriangleAbi = pointPolyAbi + 1;
constexpr uint32_t missionResultAbi = aniTriangleAbi + 1;
constexpr uint32_t ngiMatrixAbi = missionResultAbi + 1;
constexpr uint32_t variationAbi = ngiMatrixAbi + 1;
constexpr uint32_t unitCostAbi = variationAbi + 1;
constexpr uint32_t lzhTreeAbi = unitCostAbi + 1;
constexpr uint32_t lzssAbi = lzhTreeAbi + 1;
constexpr uint32_t tfntAbi = lzssAbi + 1;
constexpr uint32_t aiConditionAbi = tfntAbi + 1;
constexpr uint32_t terrainSettingsAbi = aiConditionAbi + 1;
constexpr uint32_t sunParamsAbi = terrainSettingsAbi + 1;
constexpr uint32_t pointProjectionAbi = sunParamsAbi + 1;
constexpr uint32_t crtMemcmpAbi = pointProjectionAbi + 1;
constexpr uint32_t crtStrcmpAbi = crtMemcmpAbi + 1;
constexpr uint32_t crtStrncmpAbi = crtStrcmpAbi + 1;
constexpr uint32_t normalAbi = crtStrncmpAbi + 1;
constexpr uint32_t bcurveAbi = normalAbi + 1;
constexpr uint32_t bunaryAbi = bcurveAbi + 1;
constexpr uint32_t cxxThrowAbi = bunaryAbi + 1;
constexpr uint32_t calendarAbi = cxxThrowAbi + 1;
constexpr uint32_t aiLoadAbi = calendarAbi + 1;
constexpr uint32_t aiClassAbi = aiLoadAbi + 1;
constexpr uint32_t aiControlAbi = aiClassAbi + 1;
constexpr uint32_t aiRestoreAbi = aiControlAbi + 1;
constexpr uint32_t aiNanAbi = aiRestoreAbi + 1;
constexpr uint32_t aiParityAbi = aiNanAbi + 1;
constexpr uint32_t behaviorStringAbi = aiParityAbi + 1;
constexpr uint32_t behaviorValueAbi = behaviorStringAbi + 1;
constexpr uint32_t exitListAbi = behaviorValueAbi + 1;
constexpr uint32_t expFractionAbi = exitListAbi + 1;
constexpr uint32_t expZeroAbi = expFractionAbi + 1;
constexpr uint32_t divCoreAbi = expZeroAbi + 1;
constexpr uint32_t divPairAbi = divCoreAbi + 1;
constexpr uint32_t divSaveAbi = divPairAbi + 1;
constexpr uint32_t divSwitchAbi = divSaveAbi + 1;
constexpr uint32_t divMemoryAbi = divSwitchAbi + 1;
constexpr uint32_t remCoreAbi = divMemoryAbi + 1;
constexpr uint32_t remPairAbi = remCoreAbi + 1;
constexpr uint32_t remEntryAbi = remPairAbi + 1;
constexpr uint32_t op9CapAbi = remEntryAbi + 1;
constexpr uint32_t op9QuadAbi = op9CapAbi + 1;
constexpr uint32_t op9InitAbi = op9QuadAbi + 1;
constexpr uint32_t ngiReturnAbi = op9InitAbi + 1;
constexpr uint32_t ngiTextureAbi = ngiReturnAbi + 1;
constexpr uint32_t ngiRowsAbi = ngiTextureAbi + 1;
constexpr uint32_t ngiProjectAbi = ngiRowsAbi + 1;
constexpr uint32_t ngiDrawAbi = ngiProjectAbi + 1;
constexpr uint32_t netQueryAbi = ngiDrawAbi + 1;
constexpr uint32_t joyQueryAbi = netQueryAbi + 1;
constexpr uint32_t joyDeviceAbi = joyQueryAbi + 1;
constexpr uint32_t ngiFastAbi = joyDeviceAbi + 1;
constexpr uint32_t ngiRenderAbi = ngiFastAbi + 1;
constexpr uint32_t ngiTexelAbi = ngiRenderAbi + 1;
constexpr uint32_t ngiStartupAbi = ngiTexelAbi + 1;
constexpr uint32_t ngiConstructAbi = ngiStartupAbi + 1;
constexpr uint32_t controlCameraMotionAbi = ngiConstructAbi + 1;
constexpr uint32_t controlTimelineAbi = controlCameraMotionAbi + 1;
constexpr uint32_t controlTimelineInverseAbi = controlTimelineAbi + 1;
constexpr uint32_t controlTimelineInitAbi = controlTimelineInverseAbi + 1;
constexpr uint32_t controlTimelineTargetAbi = controlTimelineInitAbi + 1;
constexpr uint32_t controlTimelineDeadlineAbi = controlTimelineTargetAbi + 1;

struct ComparisonPacket {
    uint32_t leftOffset, rightOffset, count, guard;
    BYTE left[32], right[32];
};
static_assert(sizeof(ComparisonPacket) == 80 && alignof(ComparisonPacket) == 4);

// Ngi32.dll 0x1afe0 uses EBP and EBX as scratch. 0x1b0ae consumes EBX.
__declspec(naked) uint32_t __cdecl callLzh(void*, uint32_t)
{
    __asm {
        push ebp
        push ebx
        mov ebx, [esp+16]
        call dword ptr [esp+12]
        pop ebx
        pop ebp
        ret
    }
}

constexpr uint32_t lzhBytes = 0x3e09c - 0x3b94c;

uint32_t lzhTree(void* entry, BYTE* memory, BYTE* packet, uint32_t length, uint16_t& control)
{
    BYTE before[lzhBytes];
    std::memcpy(before, memory, lzhBytes);
    std::memcpy(memory, packet, lzhBytes);
    uint32_t result = callLzh(memory - 0x3b94c + 0x1afe0, 0);
    for (uint32_t i = lzhBytes; i < length; i += 2) {
        result = callLzh(entry, packet[i] | (packet[i + 1] << 8));
    }
    control = readControlWord();
    std::memcpy(packet, memory, lzhBytes);
    std::memcpy(memory, before, lzhBytes);
    return result;
}

// Ngi32.dll 0x1d560. Plane, start, end, destination, global threshold.
uint32_t segmentPlane(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    using Test = uint32_t (__fastcall *)(void*, void*, void*, void*);
    BYTE saved[4];
    std::memcpy(saved, memory, 4);
    std::memcpy(memory, packet + 52, 4);
    const auto result = reinterpret_cast<Test>(entry)(packet, packet + 16, packet + 28, packet + 40);
    control = readControlWord();
    std::memcpy(packet + 52, memory, 4);
    std::memcpy(memory, saved, 4);
    return result;
}

// AniMesh.dll. Normalize returned destination pointers to packet offsets.
uint32_t aniGeometry(uint32_t abi, void* entry, BYTE* packet, uint16_t& control)
{
    uint32_t result;
    if (abi == aniVectorAbi) {
        using Make = BYTE* (__thiscall *)(void*, uint32_t, uint32_t, uint32_t);
        uint32_t xyz[3];
        std::memcpy(xyz, packet, sizeof(xyz));
        const auto out = reinterpret_cast<Make>(entry)(packet + 12, xyz[0], xyz[1], xyz[2]);
        result = reinterpret_cast<uint32_t>(out) - reinterpret_cast<uint32_t>(packet);
    } else if (abi == aniScaleAbi) {
        using Scale = BYTE* (__fastcall *)(void*, void*, uint32_t);
        uint32_t factor;
        std::memcpy(&factor, packet + 12, 4);
        const auto out = reinterpret_cast<Scale>(entry)(packet + 16, packet, factor);
        result = reinterpret_cast<uint32_t>(out) - reinterpret_cast<uint32_t>(packet);
    } else {
        using Plane = void (__fastcall *)(void*, void*, void*);
        reinterpret_cast<Plane>(entry)(packet + 24, packet, packet + 12);
        result = 0;
    }
    control = readControlWord();
    return result;
}

// Effect.dll 0x2220 takes the middle word by address. 0x2680 instead
// uses three global DWORDs and returns its offset on the x87 stack.
uint32_t fxRng(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    uint32_t result;
    if (!memory) {
        __asm {
            mov ecx, packet
            add ecx, 4
            call entry
            mov result, eax
        }
    } else {
        BYTE saved[12];
        std::memcpy(saved, memory, sizeof(saved));
        std::memcpy(memory, packet, sizeof(saved));
        __asm {
            mov ecx, packet
            push dword ptr [ecx+12]
            call entry
            mov result, eax
            mov ecx, packet
            fstp tbyte ptr [ecx+16]
        }
        std::memcpy(packet, memory, sizeof(saved));
        std::memcpy(memory, saved, sizeof(saved));
    }
    control = readControlWord();
    return result;
}

// Behavior.dll GOG. ECX points at the eight-byte timer. Preserve both
// globals, including all eight bytes written by the two calls to 0x1000.
uint32_t behaviorTimer(void* entry, BYTE* scratch, BYTE* packet, uint16_t& control)
{
    BYTE* rng = scratch + (0x63c1c - 0x5d0e0);
    const uint32_t rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(scratch) + 0x5d0e0;
    BYTE* receiver = packet;
    if (rva == 0x2ccb0) packet += 0x58;
    BYTE saved[12];
    std::memcpy(saved, rng, 4);
    std::memcpy(saved + 4, scratch, 8);
    std::memcpy(rng, packet + 8, 4);
    std::memcpy(scratch, packet + 12, 8);
    uint32_t result;
    __asm {
        mov ecx, packet
        mov eax, [ecx+28]
        cmp rva, 4c540h
        je invokeTimer
        cmp rva, 4c4c0h
        jne oneArgument
        push dword ptr [ecx+24]
    oneArgument:
        push dword ptr [ecx+20]
    invokeTimer:
        mov ecx, receiver
        call entry
        mov result, eax
        mov edx, packet
        fnstsw word ptr [edx+32]
    }
    control = readControlWord();
    std::memcpy(packet + 8, rng, 4);
    std::memcpy(packet + 12, scratch, 8);
    std::memcpy(rng, saved, 4);
    std::memcpy(scratch, saved + 4, 8);
    return result;
}

// World3D.dll RVA 0x3030, cdecl. Pass the fraction as raw bits, including sNaNs.
uint32_t material(void* entry, BYTE* packet, uint16_t& control)
{
    using Entry = uint32_t (__cdecl *)(const BYTE*, const BYTE*, uint32_t, BYTE*, uint32_t);
    uint32_t mask, fraction;
    std::memcpy(&mask, packet, 4);
    std::memcpy(&fraction, packet + 4, 4);
    const uint32_t result = reinterpret_cast<Entry>(entry)(
        packet + 8, packet + 80, fraction, packet + 152, mask);
    uint16_t status;
    __asm fnstsw status
    control = readControlWord();
    std::memcpy(packet + 224, &status, 2);
    return result;
}

// Control.dll 0x34d21. Record TOP before removing the returned ST(0).
uint32_t frnd(void* entry, BYTE* packet)
{
    __asm {
        mov edx, packet
        fldcw word ptr [edx]
        push dword ptr [edx+10]
        push dword ptr [edx+6]
        call entry
        add esp, 8
        mov edx, packet
        fnstsw word ptr [edx+2]
        fnstcw word ptr [edx+4]
        fstp tbyte ptr [edx+14]
    }
    return 0;
}

// Control.dll 0x34e94. The callee rewrites its second stack argument.
uint32_t controlWord(void* entry, BYTE* packet)
{
    uint32_t result;
    __asm {
        mov edx, packet
        fldcw word ptr [edx]
        mov ecx, [edx+6]
        push dword ptr [edx+14]
        push dword ptr [edx+10]
        call entry
        mov result, eax
        mov edx, packet
        add esp, 4
        pop dword ptr [edx+14]
        fnstsw word ptr [edx+2]
        fnstcw word ptr [edx+4]
    }
    return result;
}

enum class Status : uint32_t {
    success, invalidAbi, invalidPacket, invalidMemory, changedControlWord,
    invalidEntry, importProtectionChangeFailed, importProtectionRestoreFailed,
    changedJoystickGlobals, invalidJoystickCall, invalidLauncherCall, invalidSettingsCall,
    invalidNetDialogCall
};

#include "joystick.inl"
#include "launcher.inl"
#include "settings.inl"
#include "terrain_settings.inl"
#include "sun_params.inl"
#include "point_projection.inl"
#include "normal.inl"
#include "net_dialog.inl"
#include "net_query.inl"
#include "joy_query.inl"
#include "joy_device.inl"
#include "satellite.inl"
#include "behavior_profile.inl"
#include "behavior_string.inl"
#include "behavior_value.inl"
#include "exit_list.inl"
#include "control_resource.inl"
#include "control_camera_motion.inl"
#include "control_timeline.inl"
#include "command_link.inl"
#include "nres.inl"
#include "rsli.inl"
#include "cxx_throw.inl"
#include "ai_math.inl"
#include "division.inl"
#include "remainder.inl"
#include "hemisphere.inl"
#include "ngi_texture.inl"
#include "ngi_rows.inl"
#include "ngi_project.inl"
#include "ngi_fast.inl"
#include "ngi_draw.inl"
#include "ngi_render.inl"
#include "ngi_texel.inl"
#include "ngi_startup.inl"
#include "ngi_construct.inl"
#include "ngi_stages.inl"
#include "lzss.inl"
#include "tfnt.inl"
#include "ai_condition.inl"
#include "camera.inl"
#include "mesh.inl"
#include "mission_result.inl"
#include "variation.inl"
#include "unit_cost.inl"

// Ngi32.dll 0x7030 returns the projection destination, 0x9450 leaves the
// source camera pointer in EAX. Normalize both addresses to packet offsets.
Status ngiMatrix(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& value)
{
    const auto rva = reinterpret_cast<uintptr_t>(entry)
        - (reinterpret_cast<uintptr_t>(memory) - 0x31684);
    if (rva != 0x7030 && rva != 0x9450) return Status::invalidEntry;
    auto* const camera = packet + 0x844;
    auto* const output = packet + 0x884;
    BYTE* old;
    std::memcpy(&old, packet + 0x840, sizeof(old));
    if (rva == 0x9450) {
        std::memcpy(packet + 0x840, &camera, sizeof(camera));
    }
    using Entry = BYTE* (__thiscall *)(BYTE*, BYTE*);
    auto* const result = reinterpret_cast<Entry>(entry)(packet, output);
    control = readControlWord();
    if (rva == 0x9450) {
        if (std::memcmp(packet + 0x840, &camera, sizeof(camera)) != 0) return Status::invalidMemory;
        std::memcpy(packet + 0x840, &old, sizeof(old));
    }
    if (result != (rva == 0x7030 ? output : camera)) return Status::invalidMemory;
    value = static_cast<uint32_t>(result - packet);
    return Status::success;
}

// Control.dll, interface at owner + 0x0c. Two argument words precede the
// interface. The pointer table is followed by devices in reverse order.
constexpr uint32_t deviceTable = 0x5c4;
constexpr uint32_t deviceBytes = 0x50; // +0x48 descriptor pointer, +0x4c tag
bool validDevices(const BYTE* packet, uint32_t length, uint32_t rva)
{
    auto word = [packet](uint32_t offset) {
        uint32_t value;
        std::memcpy(&value, packet + offset, 4);
        return value;
    };
    if (length < deviceTable || word(0x5bc) != deviceTable) {
        return false;
    }
    const uint32_t count = word(0x5c0);
    if (length != deviceTable + uint64_t(count) * (4 + deviceBytes)) {
        return false;
    }
    // The scaled index in 0x2c3a0 wraps before the load.
    const uint32_t index = rva == 0x2c3a0 ? (word(0) & 0x3fffffff) : word(0);
    if ((rva == 0x2c390 || rva == 0x2c3a0) && index >= count) {
        return false;
    }
    for (uint32_t i = 0; i < count; ++i) {
        const uint32_t row = length - (i + 1) * deviceBytes;
        if (word(deviceTable + 4 * i) != row || word(row + 0x48) != row + 0x4c) {
            return false;
        }
        if (rva == 0x2c3a0 && i == index) {
            const uint32_t address = 0x3ccc8u + 4u * word(row + 0x4c);
            if (address < 0x3ccc4u || address > 0x3cd84u) {
                return false;
            }
        }
    }
    return true;
}

Status controlDevices(void* entry, BYTE* memory, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& result)
{
    const uint32_t rva = reinterpret_cast<uint32_t>(entry) - reinterpret_cast<uint32_t>(memory) + 0x3ccc8;
    if (rva != 0x8830 && rva != 0x2c390 && rva != 0x2c3a0 && rva != 0x2c3c0 && rva != 0x2ea80) {
        return Status::invalidEntry;
    }
    if (!validDevices(packet, length, rva)) {
        return Status::invalidPacket;
    }
    const uint32_t count = (length - deviceTable) / (4 + deviceBytes);
    auto relocate = [=](uint32_t delta) {
        rebase(packet + 0x5bc, delta);
        for (uint32_t i = 0; i < count; ++i) {
            rebase(packet + deviceTable + i * 4, delta);
            rebase(packet + length - (i + 1) * deviceBytes + 0x48, delta);
        }
    };
    uint32_t args[2];
    std::memcpy(args, packet, sizeof(args));
    const uint32_t base = reinterpret_cast<uint32_t>(packet);
    relocate(base);
    if (rva == 0x2ea80) {
        // The outer interface at owner + 8 forwards (start, tag) to slot +0x44.
        uint32_t outer[13] = {};
        outer[12] = base + 0x0c;
        uint32_t before[13];
        std::memcpy(before, outer, sizeof(outer));
        const uint32_t table = reinterpret_cast<uint32_t>(memory) - 0x3ccc8 + 0x3b4fc;
        uint32_t saved;
        std::memcpy(&saved, packet + 0x0c, 4);
        std::memcpy(packet + 0x0c, &table, 4);
        using Search = uint32_t (__stdcall *)(void*, uint32_t, uint32_t);
        result = reinterpret_cast<Search>(entry)(outer, args[1], args[0]);
        if (std::memcmp(packet + 0x0c, &table, 4) || std::memcmp(before, outer, sizeof(outer))) {
            return Status::invalidMemory;
        }
        std::memcpy(packet + 0x0c, &saved, 4);
    } else if (rva == 0x2c3c0) {
        using Find = uint32_t (__fastcall *)(void*, uint32_t, uint32_t);
        result = reinterpret_cast<Find>(entry)(packet + 0x0c, args[0], args[1]);
    } else {
        using Get = uint32_t (__fastcall *)(void*, uint32_t);
        result = reinterpret_cast<Get>(entry)(packet + 0x0c, args[0]);
    }
    control = readControlWord();
    relocate(0u - base);
    return Status::success;
}

// Effect.dll 0x7b00 / 0x7b40. Object, document header, now (raw f32), mode.
constexpr uint32_t fxHeader = 0x14c;
constexpr uint32_t fxArgs = fxHeader + 0x3c;
Status effectClock(bool restart, void* entry, BYTE* packet, uint16_t& control, uint32_t& result)
{
    uint32_t header, now, mode;
    std::memcpy(&header, packet + 4, 4);
    if (header != fxHeader) {
        return Status::invalidPacket;
    }
    std::memcpy(&now, packet + fxArgs, 4);
    std::memcpy(&mode, packet + fxArgs + 4, 4);
    const uint32_t base = reinterpret_cast<uint32_t>(packet);
    rebase(packet + 4, base);
    if (restart) {
        using Restart = uint32_t (__thiscall *)(void*, uint32_t);
        result = reinterpret_cast<Restart>(entry)(packet, now);
    } else {
        using Epoch = uint32_t (__thiscall *)(void*, uint32_t, uint32_t);
        result = reinterpret_cast<Epoch>(entry)(packet, now, mode);
    }
    control = readControlWord();
    rebase(packet + 4, 0u - base);
    return Status::success;
}

constexpr uint32_t worldClockMemoryRva = 0x2a470;
constexpr uint32_t worldClockMemoryLength = 0x795158 - worldClockMemoryRva;
uint32_t clockSample;
uint32_t clockReadCount;

uint32_t WINAPI readClockSample()
{
    ++clockReadCount;
    return clockSample;
}

Status worldClock(void* entry, BYTE* memory, BYTE* packet, uint16_t& control, uint32_t& result)
{
    const uintptr_t base = reinterpret_cast<uintptr_t>(memory) - worldClockMemoryRva;
    const uintptr_t rva = reinterpret_cast<uintptr_t>(entry) - base;
    if (rva != 0x5140 && rva != 0x5160 && rva != 0x5190) {
        return Status::invalidEntry;
    }

    // DONT_RESOLVE_DLL_REFERENCES leaves the timeGetTime slot unresolved.
    const bool usesTimeImport = rva != 0x5140;
    using ReadTime = decltype(&readClockSample);
    auto slot = reinterpret_cast<ReadTime*>(base + 0x2017c);
    ReadTime originalReadTime = nullptr;
    DWORD originalProtection;
    if (usesTimeImport) {
        if (!VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &originalProtection)) {
            return Status::importProtectionChangeFailed;
        }
        originalReadTime = *slot;
        *slot = readClockSample;
    }

    // mode, game_ms, paused_ms and pause_start occupy the first 24 bytes.
    const struct {
        BYTE* address;
        uint32_t offset;
        uint32_t length;
    } globals[] = {
        {memory, 0, 4},
        {memory + (0x32a38 - worldClockMemoryRva), 4, 4},
        {memory + (0x795148 - worldClockMemoryRva), 8, 16},
    };
    BYTE initial[24];
    for (const auto& field : globals) {
        std::memcpy(initial + field.offset, field.address, field.length);
        std::memcpy(field.address, packet + field.offset, field.length);
    }
    std::memcpy(&clockSample, packet + 24, sizeof(clockSample));
    clockReadCount = 0;
    uint32_t incomingEax;
    std::memcpy(&incomingEax, packet + 28, sizeof(incomingEax));
    uint32_t outgoingEax;
    uint16_t postCallControl;
    __asm {
        cmp usesTimeImport, 0
        jne call_clock_entry
        push clockSample
    call_clock_entry:
        mov eax, incomingEax
        call entry
        fnstcw postCallControl
        mov outgoingEax, eax
    }
    control = postCallControl;
    result = outgoingEax;
    for (const auto& field : globals) {
        std::memcpy(packet + field.offset, field.address, field.length);
        std::memcpy(field.address, initial + field.offset, field.length);
    }
    std::memcpy(packet + 32, &clockReadCount, sizeof(clockReadCount));

    if (usesTimeImport) {
        *slot = originalReadTime;
        DWORD discardedProtection;
        if (!VirtualProtect(slot, sizeof(*slot), originalProtection, &discardedProtection)) {
            return Status::importProtectionRestoreFailed;
        }
    }
    return Status::success;
}

// Ngi32.dll short returns. Give every entry the same eight stack words
// and measure how many bytes RET removed, independently of the Rust signature.
uint32_t ngiReturn(void* entry, BYTE* packet)
{
    uint32_t result;
    __asm {
        mov edi, packet
        mov esi, esp
        push [edi+36]
        push [edi+32]
        push [edi+28]
        push [edi+24]
        push [edi+20]
        push [edi+16]
        push [edi+12]
        push [edi+8]
        mov eax, [edi]
        call entry
        mov edx, esp
        mov esp, esi
        sub edx, esi
        add edx, 32
        mov [edi+4], edx
        sub esp, 32
        mov esi, esp
        add edi, 8
        mov ecx, 8
        rep movsd
        add esp, 32
        mov result, eax
    }
    return result;
}

} // namespace

extern "C" Status __cdecl InvokeX87(uint32_t abi, void* entry, BYTE* memory,
    uint32_t memoryCapacity, BYTE* packet, uint32_t packetLength, uint32_t* result)
{
    if (abi > controlTimelineDeadlineAbi) {
        return Status::invalidAbi;
    }
    const bool isWorldClock = abi == worldClockAbi;
    const bool isJoystick = abi == joyRangeAbi || abi == joyPeekAbi;
    const bool isSettings = abi == controlSettingsAbi || abi == effectSettingsAbi;
    const bool isEffectClock = abi == fxEpochAbi || abi == fxRestartAbi;
    const bool isRounding = abi == frndAbi || abi == controlWordAbi;
    const Adapter* adapter = abi < worldClockAbi ? &adapters[abi] : nullptr;
    // Nine contiguous globals and a guard DWORD on each side.
    constexpr Adapter block = {global<44>, 44, 44};
    if (adapter && adapter->call == global<4> && packetLength == block.packetLength) {
        adapter = &block;
    }
    ComparisonPacket comparison;
    const bool isNgiStages = abi == ngiDrawAbi && memory &&
        entry == memory - ngiDraw::resultRva + ngiDraw::stagesRva;
    if (abi == controlTimelineDeadlineAbi) {
        if (!packet || packetLength != sizeof(controlTimelineDeadline::Packet)) return Status::invalidPacket;
        if (memory || memoryCapacity) return Status::invalidMemory;
    } else if (abi == controlTimelineInitAbi || abi == controlTimelineTargetAbi) {
        const size_t size = abi == controlTimelineInitAbi ? sizeof(controlTimelineKeys::InitPacket) : sizeof(controlTimelineKeys::TargetPacket);
        if (!packet || packetLength != size) return Status::invalidPacket;
        if (memory || memoryCapacity) return Status::invalidMemory;
    } else if (abi == controlTimelineInverseAbi) {
        if (!packet || packetLength != sizeof(controlTimelineInverse::Packet)) return Status::invalidPacket;
        if (memory || memoryCapacity) return Status::invalidMemory;
    } else if (abi == controlTimelineAbi) {
        if (!packet || packetLength != sizeof(controlTimeline::Packet)) return Status::invalidPacket;
        if (memory || memoryCapacity) return Status::invalidMemory;
    } else if (abi == controlCameraMotionAbi) {
        if (!packet || packetLength != sizeof(controlCameraMotion::Packet)) return Status::invalidPacket;
        if (memory || memoryCapacity) return Status::invalidMemory;
    } else if (abi == ngiConstructAbi) {
        if (!packet || packetLength != sizeof(ngiConstruct::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < ngiConstruct::memoryLength) return Status::invalidMemory;
    } else if (abi == ngiStartupAbi) {
        if (!packet || packetLength != sizeof(ngiStartup::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < ngiStartup::memoryLength) return Status::invalidMemory;
    } else if (abi == ngiTexelAbi) {
        if (!packet || packetLength != sizeof(ngiTexel::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < ngiTexel::memoryLength) return Status::invalidMemory;
    } else if (abi == ngiRenderAbi) {
        if (!packet || packetLength != sizeof(ngiRender::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < ngiRender::memoryLength) return Status::invalidMemory;
    } else if (abi == ngiFastAbi) {
        if (!packet || packetLength != sizeof(ngiFast::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
    } else if (abi == joyQueryAbi) {
        if (!packet || packetLength != sizeof(joyQuery::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < joyMemoryLength) return Status::invalidMemory;
    } else if (abi == joyDeviceAbi) {
        if (!packet || packetLength != sizeof(joyDevice::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < joyMemoryLength) return Status::invalidMemory;
    } else if (abi == netQueryAbi) {
        if (!packet || packetLength != 16 + 0x3a44 + 4) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x40) return Status::invalidMemory;
    } else if (abi == ngiDrawAbi) {
        const auto requiredLength = isNgiStages ? sizeof(ngiDraw::StagesPacket) : sizeof(ngiDraw::Packet);
        if (!packet || packetLength != requiredLength) return Status::invalidPacket;
        if (!memory || memoryCapacity < ngiDraw::memoryLength) return Status::invalidMemory;
    } else if (abi == ngiProjectAbi) {
        if (!packet) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x3a368 - 0x3a0b4) return Status::invalidMemory;
    } else if (abi == ngiRowsAbi) {
        if (!packet || packetLength != sizeof(ngiRows::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x3a468 - 0x3a19c) return Status::invalidMemory;
    } else if (abi == ngiTextureAbi) {
        if (!packet || packetLength != sizeof(ngiTexture::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x3e608 - 0x31110) return Status::invalidMemory;
    } else if (abi == ngiReturnAbi) {
        if (!packet || packetLength != 40) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi >= op9CapAbi) {
        if (!packet || packetLength != (abi == op9InitAbi ? 100976u : 144u)) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x75188 - 0x64090) return Status::invalidMemory;
    } else if (abi >= divMemoryAbi) {
        if (!packet || packetLength != 160) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == divSwitchAbi) {
        if (!packet || packetLength != 144) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi >= divCoreAbi) {
        if (!packet || packetLength != 88) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == expFractionAbi || abi == expZeroAbi) {
        if (!packet || packetLength != 64) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == exitListAbi) {
        if (!packet || packetLength != sizeof(exitList::Packet)) return Status::invalidPacket;
        if (!memory) return Status::invalidMemory;
    } else if (abi == behaviorValueAbi) {
        if (!packet || packetLength != 96) return Status::invalidPacket;
        if (!memory || memoryCapacity < 8) return Status::invalidMemory;
    } else if (abi == behaviorStringAbi) {
        if (!packet || packetLength != 256) return Status::invalidPacket;
        if (!memory || memoryCapacity < 0x6872c - 0x59030) return Status::invalidMemory;
    } else if (abi >= aiLoadAbi) {
        if (!packet || packetLength != 36) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
        if (abi == aiRestoreAbi && ((packet[0] & packet[12] & 0x3f) != 0x3f)) {
            return Status::invalidPacket;
        }
    } else if (abi == cxxThrowAbi) {
        if (!packet || packetLength != 32) return Status::invalidPacket;
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
    } else if (abi == calendarAbi) {
        if (!packet || packetLength != 8) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == bunaryAbi) {
        if (!packet || packetLength != 16) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == normalAbi || abi == bcurveAbi) {
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
        const size_t size = sizeof(normal::Packet) + (abi == bcurveAbi ? sizeof(normal::Curve) : 0);
        if (!packet || packetLength != size) return Status::invalidPacket;
    } else if (abi >= crtMemcmpAbi) {
        if (memory) return Status::invalidMemory;
        if (!packet || packetLength != sizeof(comparison)) return Status::invalidPacket;
        std::memcpy(&comparison, packet, sizeof(comparison));
        // Leave room for the full aligned DWORD read at the end of a span.
        if (comparison.leftOffset > 3 || comparison.rightOffset > 3 || comparison.count > 28
            || (abi == crtStrcmpAbi && (comparison.left[31] || comparison.right[31]))) {
            return Status::invalidPacket;
        }
    } else if (abi == pointProjectionAbi) {
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
        if (!packet || packetLength != sizeof(pointProjection::Packet)) return Status::invalidPacket;
    } else if (abi == sunParamsAbi) {
        if (!memory || memoryCapacity < 0x44) return Status::invalidMemory;
        if (!packet || packetLength != sizeof(sunParams::Packet)) return Status::invalidPacket;
    } else if (abi == terrainSettingsAbi) {
        if (!memory || memoryCapacity < 0x5cc) return Status::invalidMemory;
        if (!packet || !packetLength) return Status::invalidPacket;
    } else if (abi == aiConditionAbi) {
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
        if (!packet || packetLength != sizeof(aiCondition::Packet)) return Status::invalidPacket;
    } else if (abi == tfntAbi) {
        if (!memory || memoryCapacity < 0x28) return Status::invalidMemory;
        if (!packet || packetLength < tfnt::textOffset) return Status::invalidPacket;
    } else if (abi == lzssAbi) {
        if (!memory || memoryCapacity < lzss::stateBytes) return Status::invalidMemory;
        if (!packet || !lzss::valid(packet, packetLength)) return Status::invalidPacket;
    } else if (abi == lzhTreeAbi) {
        if (!memory || memoryCapacity < lzhBytes) return Status::invalidMemory;
        if (!packet || packetLength < lzhBytes || packetLength % 2) return Status::invalidPacket;
        const auto rva = packetLength == lzhBytes ? 0x1afe0 : 0x1b0ae;
        if (entry != memory - 0x3b94c + rva) return Status::invalidEntry;
        for (uint32_t i = lzhBytes; i < packetLength; i += 2) {
            if ((packet[i] | (packet[i + 1] << 8)) >= 314) return Status::invalidPacket;
        }
    } else if (abi == unitCostAbi) {
        if (!packet || !unitCost::validSize(packetLength)) return Status::invalidPacket;
        if (memory) return Status::invalidMemory;
    } else if (abi == variationAbi) {
        if (!packet || packetLength != sizeof(variation::Packet)) return Status::invalidPacket;
        if (!memory || memoryCapacity < 8) return Status::invalidMemory;
    } else if (abi == ngiMatrixAbi) {
        if (!packet || packetLength != 0x8c4) return Status::invalidPacket;
        if (!memory || memoryCapacity < 4) return Status::invalidMemory;
    } else if (abi == missionResultAbi) {
        if (!packet || packetLength != 64) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 0x10a5fc - 0xe42cc) {
            return Status::invalidMemory;
        }
    } else if (abi == pointPolyAbi || abi == aniTriangleAbi) {
        if (!packet || !mesh::valid(abi, packet, packetLength)) {
            return Status::invalidPacket;
        }
        if ((abi == aniTriangleAbi && !memory) || (memory && memoryCapacity < 0x269c4 - 0x200e4)) {
            return Status::invalidMemory;
        }
    } else if (abi == segmentPlaneAbi) {
        if (!packet || packetLength != 56) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 4) {
            return Status::invalidMemory;
        }
    } else if (abi >= aniVectorAbi) {
        if (!packet || packetLength != (abi == aniVectorAbi ? 24u : abi == aniScaleAbi ? 28u : 40u)) {
            return Status::invalidPacket;
        }
        if (memory) {
            return Status::invalidMemory;
        }
    } else if (abi == fxRngAbi) {
        if (!packet || packetLength != (memory ? 26u : 12u)) {
            return Status::invalidPacket;
        }
        if (memory && memoryCapacity < 12) {
            return Status::invalidMemory;
        }
    } else if (abi == controlResourceAbi) {
        if (!packet || packetLength != 144 || !memory || memoryCapacity < 4) {
            return Status::invalidPacket;
        }
    } else if (abi == behaviorProfileAbi) {
        if (!packet || (memory && memoryCapacity < 4)) {
            return Status::invalidPacket;
        }
    } else if (abi == behaviorTimerAbi) {
        const bool embedded = memory && entry == memory - 0x5d0e0 + 0x2ccb0;
        if (!packet || packetLength != (embedded ? 0x58u + 36 : 36u)) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 0x63c20 - 0x5d0e0) {
            return Status::invalidMemory;
        }
    } else if (abi == cameraAbi) {
        if (!packet || packetLength != 0x1b8) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 0x98) {
            return Status::invalidMemory;
        }
    } else if (abi == nresAbi || abi == rsliAbi) {
        if (!packet || packetLength < (abi == rsliAbi ? 64u + 56u : 52u + 16u)) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 40) {
            return Status::invalidMemory;
        }
    } else if (abi == commandLinkAbi) {
        if (!packet || (packetLength != 12 && packetLength != 24 && packetLength != 44)) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 4) {
            return Status::invalidMemory;
        }
    } else if (abi == satelliteAbi) {
        if (!packet) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < 4) {
            return Status::invalidMemory;
        }
    } else if (abi == materialAbi) {
        if (!packet || packetLength != 226) {
            return Status::invalidPacket;
        }
        if (memory) {
            return Status::invalidMemory;
        }
    } else if (isRounding) {
        if (!packet || packetLength != (abi == frndAbi ? 24u : 18u)
            || (abi == frndAbi && (packet[0] & 0x3f) != 0x3f)) {
            return Status::invalidPacket;
        }
        if (memory) {
            return Status::invalidMemory;
        }
    } else if (isEffectClock) {
        if (!packet || packetLength != fxArgs + 8) {
            return Status::invalidPacket;
        }
        if (memory) {
            return Status::invalidMemory;
        }
    } else if (isSettings || abi == netDialogAbi || abi == controlDevicesAbi) {
        if (!packet) {
            return Status::invalidPacket;
        }
        if (!memory) {
            return Status::invalidMemory;
        }
    } else if (abi == launcherAbi) {
        if (!packet || packetLength != 300) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < launcherStateBytes) {
            return Status::invalidMemory;
        }
    } else if (isJoystick) {
        if (!packet) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < joyMemoryLength) {
            return Status::invalidMemory;
        }
    } else if (isWorldClock) {
        if (!packet || packetLength != 36) {
            return Status::invalidPacket;
        }
        if (!memory || memoryCapacity < worldClockMemoryLength) {
            return Status::invalidMemory;
        }
    } else {
        if (!adapter) return Status::invalidAbi;
        if (!packet || (adapter->packetLength == 0
            ? !validPolygon(packet, packetLength, adapter->call == vertices)
            : packetLength != adapter->packetLength)) {
            return Status::invalidPacket;
        }
        if ((memory != nullptr) != (adapter->memoryLength != 0)
            || adapter->memoryLength > memoryCapacity) {
            return Status::invalidMemory;
        }
    }

    __declspec(align(16)) BYTE saved[512];
    const uint16_t gameControl = 0x007f;
    uint16_t control;
    __asm {
        fxsave saved
        fninit
        fldcw gameControl
    }
    uint32_t value;
    Status status = Status::success;
    if (abi == controlTimelineDeadlineAbi) {
        status = controlTimelineDeadline::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == controlTimelineInitAbi || abi == controlTimelineTargetAbi) {
        status = abi == controlTimelineInitAbi ? controlTimelineKeys::initialize(entry, memory, packet, value) : controlTimelineKeys::setTarget(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == controlTimelineInverseAbi) {
        status = controlTimelineInverse::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == controlTimelineAbi) {
        status = controlTimeline::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == controlCameraMotionAbi) {
        status = controlCameraMotion::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiConstructAbi) {
        status = ngiConstruct::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiStartupAbi) {
        status = ngiStartup::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiTexelAbi) {
        status = ngiTexel::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiRenderAbi) {
        status = ngiRender::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiFastAbi) {
        status = ngiFast::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == joyQueryAbi) {
        status = joyQuery::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == joyDeviceAbi) {
        status = joyDevice::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == netQueryAbi) {
        status = netQuery(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiDrawAbi) {
        status = isNgiStages ? ngiDraw::invokeStages(entry, memory, packet, value) :
            ngiDraw::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiProjectAbi) {
        status = ngiProject::invoke(entry, memory, packet, packetLength, value);
        control = readControlWord();
    } else if (abi == ngiRowsAbi) {
        status = ngiRows::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiTextureAbi) {
        status = ngiTexture::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == ngiReturnAbi) {
        value = ngiReturn(entry, packet);
        control = readControlWord();
    } else if (abi >= op9CapAbi) {
        status = hemisphere::invoke(abi, entry, memory, packet, packetLength, value);
        control = readControlWord();
    } else if (abi >= remCoreAbi) {
        value = remainderX87(entry, packet, abi);
        // These entries report the actual outgoing control word in the packet.
        __asm fldcw gameControl
        control = readControlWord();
    } else if (abi == divMemoryAbi) {
        value = divideMemory(entry, packet, control);
    } else if (abi == divSwitchAbi) {
        value = divideSwitch(entry, packet, control);
    } else if (abi >= divCoreAbi) {
        value = dividePair(entry, packet, abi - divCoreAbi);
        control = readControlWord();
    } else if (abi == expFractionAbi || abi == expZeroAbi) {
        value = exponentPart(entry, packet);
        control = readControlWord();
    } else if (abi == exitListAbi) {
        status = exitList::invoke(entry, memory, memoryCapacity, packet, value);
        control = readControlWord();
    } else if (abi == behaviorValueAbi) {
        status = behaviorValue::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == behaviorStringAbi) {
        status = behaviorString::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi >= aiLoadAbi) {
        value = aiMath::invoke(abi, entry, packet);
        control = readControlWord();
    } else if (abi == cxxThrowAbi) {
        status = cxxThrow::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == calendarAbi) {
        using Calendar = uint32_t (__fastcall *)(int32_t, int32_t);
        int32_t args[2];
        std::memcpy(args, packet, sizeof(args));
        value = reinterpret_cast<Calendar>(entry)(args[0], args[1]);
        control = readControlWord();
    } else if (abi == bunaryAbi) {
        value = bunary(entry, memory, packet, control);
    } else if (abi == normalAbi || abi == bcurveAbi) {
        status = normal::invoke(entry, memory, packet, value, abi == bcurveAbi);
        control = readControlWord();
    } else if (abi >= crtMemcmpAbi) {
        using Strings = int (__cdecl *)(const BYTE*, const BYTE*);
        using Counted = int (__cdecl *)(const BYTE*, const BYTE*, uint32_t);
        const BYTE* left = comparison.left + comparison.leftOffset;
        const BYTE* right = comparison.right + comparison.rightOffset;
        value = abi == crtStrcmpAbi
            ? reinterpret_cast<Strings>(entry)(left, right)
            : reinterpret_cast<Counted>(entry)(left, right, comparison.count);
        control = readControlWord();
        std::memcpy(packet, &comparison, sizeof(comparison));
    } else if (abi == pointProjectionAbi) {
        status = pointProjection::invoke(entry, memory, packet, value);
        control = readControlWord();
    } else if (abi == sunParamsAbi) {
        status = sunParams::invoke(entry, memory, *reinterpret_cast<sunParams::Packet*>(packet), value);
        control = readControlWord();
    } else if (abi == terrainSettingsAbi) {
        status = terrainSettings::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == aiConditionAbi) {
        status = aiCondition::invoke(entry, memory, packet, control, value);
    } else if (abi == tfntAbi) {
        status = tfnt::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == lzssAbi) {
        value = lzss::invoke(entry, memory, packet, control);
    } else if (abi == lzhTreeAbi) {
        value = lzhTree(entry, memory, packet, packetLength, control);
    } else if (abi == unitCostAbi) {
        status = unitCost::invoke(entry, packet, packetLength, control, value);
    } else if (abi == variationAbi) {
        status = variation::invoke(entry, memory, packet, control, value);
    } else if (abi == ngiMatrixAbi) {
        status = ngiMatrix(entry, memory, packet, control, value);
    } else if (abi == missionResultAbi) {
        status = missionResult::invoke(entry, memory, packet, control, value);
    } else if (abi == pointPolyAbi || abi == aniTriangleAbi) {
        status = mesh::invoke(abi, entry, memory, packet, control, value);
    } else if (abi == segmentPlaneAbi) {
        value = segmentPlane(entry, memory, packet, control);
    } else if (abi >= aniVectorAbi) {
        value = aniGeometry(abi, entry, packet, control);
    } else if (abi == fxRngAbi) {
        value = fxRng(entry, memory, packet, control);
    } else if (abi == controlResourceAbi) {
        status = controlResource::invoke(entry, memory, packet, control, value);
    } else if (abi == behaviorProfileAbi) {
        status = behaviorProfile::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == behaviorTimerAbi) {
        value = behaviorTimer(entry, memory, packet, control);
    } else if (abi == cameraAbi) {
        status = camera::invoke(entry, memory, packet, control, value);
    } else if (abi == rsliAbi) {
        status = rsli::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == nresAbi) {
        status = nres::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == commandLinkAbi) {
        status = commandLink::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == satelliteAbi) {
        status = satellite::invoke(entry, memory, packet, packetLength, control, value);
    } else if (abi == materialAbi) {
        value = material(entry, packet, control);
    } else if (isRounding) {
        // The post-call CW is part of the result, including intentional changes.
        value = abi == frndAbi ? frnd(entry, packet) : controlWord(entry, packet);
        __asm fldcw gameControl
        control = readControlWord();
    } else if (abi == controlDevicesAbi) {
        status = controlDevices(entry, memory, packet, packetLength, control, value);
    } else if (isEffectClock) {
        status = effectClock(abi == fxRestartAbi, entry, packet, control, value);
    } else if (abi == netDialogAbi) {
        status = netDialog(entry, memory, memoryCapacity, packet, packetLength, control, value);
    } else if (isSettings) {
        status = settings(abi == effectSettingsAbi, entry, memory, memoryCapacity, packet,
            packetLength, control, value);
    } else if (abi == launcherAbi) {
        status = launcher(entry, memory, packet, control, value);
    } else if (isJoystick) {
        status = joystick(abi, entry, memory, packet, packetLength, control, value);
    } else if (isWorldClock) {
        status = worldClock(entry, memory, packet, control, value);
    } else {
        value = adapter->call(entry, memory, packet, control);
    }
    __asm fxrstor saved
    if (status != Status::success) {
        return status;
    }
    if (control != gameControl) {
        return Status::changedControlWord;
    }
    *result = value;
    return Status::success;
}
