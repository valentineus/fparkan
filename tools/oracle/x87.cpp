#include <windows.h>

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

uint32_t global(void* entry, BYTE* memory, BYTE* packet, uint16_t& control)
{
    using Entry = void (__cdecl *)();
    uint32_t initial;
    std::memcpy(&initial, memory, sizeof(initial));
    std::memcpy(memory, packet, sizeof(initial));
    reinterpret_cast<Entry>(entry)();
    control = readControlWord();
    std::memcpy(packet, memory, sizeof(initial));
    std::memcpy(memory, &initial, sizeof(initial));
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

struct Adapter {
    uint32_t (*call)(void* entry, BYTE* memory, BYTE* packet, uint16_t& control);
    uint32_t packetLength;
    uint32_t memoryLength;
};

// Keep the indices in sync with X87Abi in InvokeOriginal.ps1.
constexpr Adapter adapters[] = {
    {sincos, 18, 0},
    {ftol, 18, 0},
    {roundToGlobal, 18, 8},
    {uintpair, 20, 0},
    {global, 4, 4},
    {angles, 24, 0},
    {dimensions, 36, 0},
    {polygon, 0, 0},
    {vertices, 0, 0},
};

enum class Status : uint32_t {
    success, invalidAbi, invalidPacket, invalidMemory, changedControlWord
};

} // namespace

extern "C" Status __cdecl InvokeX87(uint32_t abi, void* entry, BYTE* memory,
    uint32_t memoryCapacity, BYTE* packet, uint32_t packetLength, uint32_t* result)
{
    if (abi >= _countof(adapters)) {
        return Status::invalidAbi;
    }
    const Adapter& adapter = adapters[abi];
    if (!packet || (adapter.packetLength == 0
        ? !validPolygon(packet, packetLength, adapter.call == vertices)
        : packetLength != adapter.packetLength)) {
        return Status::invalidPacket;
    }
    if ((memory != nullptr) != (adapter.memoryLength != 0)
        || adapter.memoryLength > memoryCapacity) {
        return Status::invalidMemory;
    }

    __declspec(align(16)) BYTE saved[512];
    const uint16_t gameControl = 0x007f;
    uint16_t control;
    __asm {
        fxsave saved
        fninit
        fldcw gameControl
    }
    const uint32_t value = adapter.call(entry, memory, packet, control);
    __asm fxrstor saved
    if (control != gameControl) {
        return Status::changedControlWord;
    }
    *result = value;
    return Status::success;
}
