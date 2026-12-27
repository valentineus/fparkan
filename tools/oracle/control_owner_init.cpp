// SHA-checked x86 fixture for the message 4, argument 0 prefix of Control +0x7830.
// Only the mapped image in this process is patched. The three later recalculations
// are outside this prefix and are replaced with NOPs.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Event { Word selector, value; };
struct Packet {
    Word flags, queue, world, secondary, limit;
    std::array<Word, 10> values;
    std::array<Word, 4> indices;
    std::array<Word, 0x5c4 / 4> owner;
    std::array<std::array<Word, 18>, 5> devices;
    Word count;
    std::array<Event, 12> events;
};
static_assert(sizeof(Packet) == (5 + 10 + 4 + 0x5c4 / 4 + 5 * 18 + 1 + 24) * 4);
static Packet* active;
static bool valid;
static constexpr Word OWNER = 0x10000000, TABLE = 0x20000000;
static constexpr Word selectors[] = {6, 0xb, 0x18, 0x20, 0x201, 0x10, 0x28, 0x204, 0x13, 0x29};

static void record(Word selector, Word value) {
    if (active->count >= active->events.size()) { valid = false; return; }
    active->events[active->count++] = {selector, value};
}
static void __fastcall query(Word* self, Word selector, Word* output) {
    const auto base = reinterpret_cast<std::uintptr_t>(active->owner.data());
    const auto address = reinterpret_cast<std::uintptr_t>(output);
    if (self != active->owner.data() || address < base || address >= base + sizeof(active->owner)) {
        valid = false; return;
    }
    record(selector, static_cast<Word>(address - base));
    for (unsigned i = 0; i < std::size(selectors); ++i) {
        if (selector == selectors[i]) {
            *output = active->values[i];
            if (selector == 0x29) {
                if (active->flags & 1) self[0x20 / 4] = active->secondary;
                if (active->flags & 2) self[0x5c0 / 4] = active->limit;
            }
            return;
        }
    }
    valid = false;
}
static Word __cdecl get_queue() {
    record(0xffff0001, active->owner[0x3c / 4]);
    return active->queue;
}
static Word __cdecl get_world() {
    record(0xffff0002, active->owner[0x40 / 4]);
    return active->world;
}
static bool patch_call(BYTE* image, Word rva, void* destination) {
    auto* site = image + rva;
    if (site[0] != 0xe8) return false;
    if (!destination) {
        std::memset(site, 0x90, 5);
    } else {
        const auto displacement = static_cast<Word>(reinterpret_cast<std::uintptr_t>(destination) -
                                                    reinterpret_cast<std::uintptr_t>(site + 5));
        std::memcpy(site + 1, &displacement, 4);
    }
    return true;
}
static bool run(BYTE* image, Packet& packet) {
    if (packet.owner[0x5bc / 4] != TABLE || packet.owner[0x5c0 / 4] > 4 || packet.limit > 4) return false;
    for (const auto index : packet.indices) if (index >= packet.devices.size()) return false;
    active = &packet; valid = true;
    packet.count = 0; packet.events.fill({});
    const Word saved_vtable = packet.owner[0], saved_table = packet.owner[0x5bc / 4];
    const void* vtable[] = {reinterpret_cast<void*>(query)};
    std::array<Word*, 4> table{};
    for (unsigned i = 0; i < table.size(); ++i) table[i] = packet.devices[packet.indices[i]].data();
    packet.owner[0] = reinterpret_cast<Word>(vtable);
    packet.owner[0x5bc / 4] = reinterpret_cast<Word>(table.data());
    void* entry = image + 0x7830;
    Word* owner = packet.owner.data();
    __asm {
        push 0
        mov edx, 4
        mov ecx, owner
        call dword ptr [entry]
    }
    if (packet.owner[0x1b8 / 4] != reinterpret_cast<Word>(owner)) valid = false;
    packet.owner[0x1b8 / 4] = OWNER;
    const Word used = packet.owner[0x5c0 / 4];
    if (used > table.size()) return false;
    std::array<bool, 5> normalized{};
    for (Word i = 0; i < used; ++i) {
        const auto index = packet.indices[i];
        if (normalized[index]) continue;
        normalized[index] = true;
        auto& device = packet.devices[index];
        if (device[15] != reinterpret_cast<Word>(owner) || device[17] != reinterpret_cast<Word>(owner + 1)) valid = false;
        device[15] = OWNER; device[17] = OWNER + 4;
    }
    packet.owner[0] = saved_vtable; packet.owner[0x5bc / 4] = saved_table;
    active = nullptr;
    return valid;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    DWORD protection;
    if (!VirtualProtect(image + 0x798f, 0x78, PAGE_EXECUTE_READWRITE, &protection)) return 7;
    const bool patched = patch_call(image, 0x798f, reinterpret_cast<void*>(get_queue)) &&
        patch_call(image, 0x7997, reinterpret_cast<void*>(get_world)) &&
        patch_call(image, 0x79f4, nullptr) && patch_call(image, 0x79fb, nullptr) && patch_call(image, 0x7a02, nullptr);
    FlushInstructionCache(GetCurrentProcess(), image + 0x798f, 0x78);
    DWORD ignored;
    VirtualProtect(image + 0x798f, 0x78, protection, &ignored);
    if (!patched) return 8;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(packet) || !run(image, packet)) return 4;
        if (std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
