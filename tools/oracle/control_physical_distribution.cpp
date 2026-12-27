// SHA-checked x86 Control.dll +0x10ba0, with the real +0x10f30 row update.
// The final +0x11130 is observed at its boundary.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 11>;
using Event = std::array<Word, 6>;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct Stack { Word status, tags; Registers registers; };
struct Image { Word control, status, tags, pointers[4]; Registers registers; };
struct Packet {
    Word delta, mode, revive, behavior, error, replacement_count, replacement_amount, replacement_error;
    std::array<Word, 0x61c / 4> owner;
    std::array<std::array<Row, 8>, 2> rows;
    std::array<Word, 8> maxima;
    Stack stack;
    Word event_count;
    std::array<Event, 128> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108);
static_assert(sizeof(Packet) == (8 + 0x61c / 4 + 2 * 8 * 11 + 8 + 22 + 1 + 128 * 6) * 4);
static constexpr Word ROW_A = 0x20000000, ROW_B = 0x21000000;
// Select the entry point on the command line, leaving old packets unchanged.
static bool message_31;
static Packet* active;
static BYTE* image;
static bool valid;

static void event(Word kind, Word ordinal, Word value, Word extra = 0) {
    if (active->event_count >= active->events.size()) { valid = false; return; }
    const auto& owner = active->owner;
    active->events[active->event_count++] = {
        kind, ordinal, value, extra, owner[0x590 / 4], reinterpret_cast<const BYTE*>(owner.data())[0x598]};
}
static void __fastcall maximum(Word* self, Word ordinal, Word selector, Word* out) {
    if (self != active->owner.data() + 1 || ordinal >= 8 || selector != 3 || !out) {
        valid = false; return;
    }
    event(0xc, ordinal, 0);
    *out = active->maxima[ordinal];
    if (active->behavior & 1) {
        auto* row = reinterpret_cast<Row*>(active->owner[0x55c / 4]);
        row[ordinal][2] = active->replacement_amount;
    }
    if (active->behavior & 2) active->owner[0x560 / 4] = active->replacement_count;
    if (active->behavior & 4)
        active->owner[0x55c / 4] = reinterpret_cast<Word>(active->rows[1].data());
}
static Word __stdcall publish(Word* self, Word ordinal, Word selector, Word ratio) {
    if (!self || ordinal >= 8 || selector != 0x200) { valid = false; return 0; }
    event(0x34, ordinal, ratio, selector);
    return 1;
}
static void __fastcall apply(Word* owner, void*, Word ordinal, Word delta, Word accumulate) {
    if (owner != active->owner.data() || ordinal >= 8) { valid = false; return; }
    event(0x10f30, ordinal, delta, accumulate);
    void* entry = image + 0x10f30;
    __asm {
        push accumulate
        push delta
        push ordinal
        mov ecx, owner
        call entry
    }
    if (active->behavior & 8) {
        active->owner[0x560 / 4] = active->replacement_count;
        active->owner[0x55c / 4] = reinterpret_cast<Word>(active->rows[1].data());
        *reinterpret_cast<Word*>(image + 0x4957c) = active->replacement_error;
    }
}
static void __fastcall cascade(Word* owner, void*, Word ordinal, Word effects) {
    if (owner != active->owner.data()) { valid = false; return; }
    event(0x11130, ordinal, effects);
}
struct Patch { Word site, target; void* replacement; };
static bool patch_call(const Patch& p) {
    BYTE* at = image + p.site;
    std::int32_t old;
    std::memcpy(&old, at + 1, 4);
    if (at[0] != 0xe8 || at + 5 + old != image + p.target) return false;
    const Word displacement = reinterpret_cast<Word>(p.replacement) - reinterpret_cast<Word>(at + 5);
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    std::memcpy(at + 1, &displacement, 4);
    FlushInstructionCache(GetCurrentProcess(), at, 5);
    VirtualProtect(at, 5, protection, &ignored);
    return true;
}
static bool run(Packet& p) {
    auto& owner = p.owner;
    if (owner[0x560 / 4] > 8 || p.replacement_count > 8 ||
        (owner[0x55c / 4] != ROW_A && owner[0x55c / 4] != ROW_B) ||
        (message_31 && p.revive > 4)) return false;
    active = &p; valid = true; p.event_count = 0; p.events.fill({});
    std::array<Word, 4> owner_vtable{};
    std::array<Word, 14> mesh_vtable{};
    std::array<Word, 1> mesh{};
    owner_vtable[3] = reinterpret_cast<Word>(&maximum);
    mesh_vtable[0x34 / 4] = reinterpret_cast<Word>(&publish);
    mesh[0] = reinterpret_cast<Word>(mesh_vtable.data());
    const Word old_vtable = owner[1], old_mesh = owner[0x20 / 4];
    owner[1] = reinterpret_cast<Word>(owner_vtable.data());
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    const Word bank = owner[0x55c / 4] == ROW_A ? 0 : 1;
    owner[0x55c / 4] = reinterpret_cast<Word>(p.rows[bank].data());
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status;
    before.tags = p.stack.tags; before.registers = p.stack.registers;
    auto& crt_errno = *reinterpret_cast<Word*>(image + 0x4957c);
    const Word old_errno = crt_errno; crt_errno = p.error;
    alignas(16) BYTE saved[512];
    Word* address = owner.data();
    Word message_result = 1;
    if (message_31) {
        Word* input = &p.delta;
        switch (p.revive) {
        case 1: input = &owner[0x58c / 4]; break;
        case 2: input = &owner[0x590 / 4]; break;
        case 3: input = &p.rows[bank][0][2]; break;
        case 4: input = &p.rows[bank][1][3]; break;
        }
        void* entry = image + 0xe980;
        message_result = 0;
        __asm {
            fxsave saved
            lea eax, before
            frstor [eax]
            push input
            push 0x31
            push address
            call entry
            mov message_result, eax
            lea eax, after
            fnsave [eax]
            fxrstor saved
        }
        p.delta = message_result;
    } else {
        void* entry = image + 0x10ba0;
        const Word delta = p.delta, mode = p.mode, revive = p.revive;
        __asm {
            fxsave saved
            lea eax, before
            frstor [eax]
            push revive
            push mode
            push delta
            mov ecx, address
            call entry
            lea eax, after
            fnsave [eax]
            fxrstor saved
        }
    }
    p.error = crt_errno; crt_errno = old_errno;
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff;
    p.stack.registers = after.registers;
    if (owner[0x55c / 4] == reinterpret_cast<Word>(p.rows[0].data())) owner[0x55c / 4] = ROW_A;
    else if (owner[0x55c / 4] == reinterpret_cast<Word>(p.rows[1].data())) owner[0x55c / 4] = ROW_B;
    else valid = false;
    owner[1] = old_vtable; owner[0x20 / 4] = old_mesh;
    active = nullptr;
    return valid && message_result == 1;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if ((argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--message-31") != 0)) ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    message_31 = argc == 3;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    const std::array<Patch, 8> patches = {{{
        0x10d4f, 0x10f30, reinterpret_cast<void*>(apply)},
        {0x10df3, 0x10f30, reinterpret_cast<void*>(apply)},
        {0x10e8f, 0x10f30, reinterpret_cast<void*>(apply)},
        {0x10ede, 0x10f30, reinterpret_cast<void*>(apply)},
        {0x10d78, 0x11130, reinterpret_cast<void*>(cascade)},
        {0x10e13, 0x11130, reinterpret_cast<void*>(cascade)},
        {0x10ea8, 0x11130, reinterpret_cast<void*>(cascade)},
        {0x10ef7, 0x11130, reinterpret_cast<void*>(cascade)}}};
    for (const auto& patch : patches) if (!patch_call(patch)) return 7;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(packet) || !run(packet) ||
            std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 4;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 5 : 0;
}
