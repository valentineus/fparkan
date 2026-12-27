// Build in an x86 Native Tools environment with /std:c++17 /O2 /W4 /WX /MT.
// The private image is checked before the gate's callee is intercepted.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Stack {
    Word status, tags;
    std::array<std::array<BYTE, 10>, 8> registers;
};
struct Image {
    Word control, status, tags, pointers[4];
    std::array<std::array<BYTE, 10>, 8> registers;
};
struct Packet {
    Word mode, global, argument;
    std::array<Word, 0xafc / 4> owner;
    std::array<Word, 6> source;
    std::array<Word, 3> velocity, output;
    Stack stack;
    Word result, calls, receiver, seen_argument;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108 && sizeof(Packet) == 744 * 4);

static Packet* active;
static void __fastcall intercept(Word* receiver, void*, Word argument) {
    ++active->calls;
    active->receiver = static_cast<Word>(receiver - active->owner.data()) * 4;
    active->seen_argument = argument;
    receiver[0] ^= 0x35ab9e21u;
    receiver[1] = argument;
}

static bool run(BYTE* base, Packet& packet) {
    if (packet.mode > 3) return false;
    auto& global = *reinterpret_cast<Word*>(base + 0x5d378);
    const Word old_global = global;
    global = packet.global;
    active = &packet;
    const Word original_pointer = packet.owner[0x24 / 4];
    const Word original_source = packet.owner[0x38 / 4];
    std::array<Word, 0x62c / 4> source{};
    std::memcpy(source.data() + 0x614 / 4, packet.source.data(), 24);
    if (packet.mode == 1) packet.owner[0x24 / 4] = reinterpret_cast<Word>(source.data());
    if (packet.mode == 2) packet.owner[0x38 / 4] = reinterpret_cast<Word>(packet.source.data());

    Image before{}, after{};
    before.control = 0x007f;
    before.status = packet.stack.status;
    before.tags = packet.stack.tags;
    before.registers = packet.stack.registers;
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        frstor before
    }
    switch (packet.mode) {
    case 0: {
        using Entry = void (__stdcall*)(void*, Word);
        reinterpret_cast<Entry>(base + 0x0cad0)(packet.owner.data(), packet.argument);
        // EAX is volatile and the Control caller ignores this void result.
        packet.result = 0;
        break;
    }
    case 1: {
        using Entry = Word (__fastcall*)(void*, void*);
        packet.result = reinterpret_cast<Entry>(base + 0x1f4b0)(packet.owner.data(), nullptr);
        break;
    }
    case 2: {
        using Entry = Word* (__thiscall*)(void*, Word*, const Word*);
        const auto result = reinterpret_cast<Entry>(base + 0x1f8c0)(
            packet.owner.data(), packet.output.data(), packet.velocity.data());
        packet.result = result == packet.output.data();
        break;
    }
    case 3: {
        using Entry = Word (__thiscall*)(void*, const Word*, Word);
        packet.result = reinterpret_cast<Entry>(base + 0x20090)(
            packet.owner.data(), packet.velocity.data(), packet.argument);
        break;
    }
    }
    __asm {
        fnsave after
        fxrstor saved
    }
    packet.stack.status = after.status & 0xffff;
    packet.stack.tags = after.tags & 0xffff;
    packet.stack.registers = after.registers;
    packet.owner[0x24 / 4] = packet.mode == 1 ? original_pointer : packet.owner[0x24 / 4];
    packet.owner[0x38 / 4] = packet.mode == 2 ? original_source : packet.owner[0x38 / 4];
    std::memcpy(packet.source.data(), source.data() + 0x614 / 4, 24);
    global = old_global;
    active = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto image = map_gog_image(argv[1], 446464, {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99,
    });
    if (!image) return 3;
    const auto base = reinterpret_cast<BYTE*>(image);
    const auto patch = base + 0x1fc00;
    std::array<BYTE, 5> saved{};
    std::memcpy(saved.data(), patch, saved.size());
    DWORD old_protection;
    if (!VirtualProtect(patch, saved.size(), PAGE_EXECUTE_READWRITE, &old_protection)) return 4;
    patch[0] = 0xe9;
    const auto relative = reinterpret_cast<Word>(&intercept) - reinterpret_cast<Word>(patch + 5);
    std::memcpy(patch + 1, &relative, sizeof(relative));
    FlushInstructionCache(GetCurrentProcess(), patch, saved.size());
    DWORD unused;
    if (!VirtualProtect(patch, saved.size(), old_protection, &unused)) return 5;
    Packet packet{};
    for (;;) {
        const size_t count = std::fread(&packet, 1, sizeof(packet), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(packet) || !run(base, packet)) return 6;
        if (std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 7;
    }
    if (!VirtualProtect(patch, saved.size(), PAGE_EXECUTE_READWRITE, &old_protection)) return 8;
    std::memcpy(patch, saved.data(), saved.size());
    FlushInstructionCache(GetCurrentProcess(), patch, saved.size());
    VirtualProtect(patch, saved.size(), old_protection, &unused);
    FreeLibrary(image);
    return std::fflush(stdout) == 0 ? 0 : 9;
}
