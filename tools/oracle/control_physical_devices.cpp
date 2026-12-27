// SHA-checked x86 Control.dll +0x12a40 fixture. Nested calls are observed at
// their boundaries in this process's private image.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Owner = std::array<Word, 0x5c4 / 4>;
using Row = std::array<Word, 11>;
using Event = std::array<Word, 12>;
struct Stack { Word status, tags; std::array<std::array<BYTE, 10>, 8> st; };
struct Image { Word control, status, tags, pointers[4]; std::array<std::array<BYTE, 10>, 8> st; };
struct Packet {
    Word mode, seconds, interface_count, alternate_count;
    Owner owner;
    std::array<std::array<Row, 8>, 2> rows;
    std::array<Word, 8> devices, kinds;
    Stack stack;
    Word event_count;
    std::array<Event, 64> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108);
static_assert(sizeof(Packet) == (4 + 0x5c4 / 4 + 2 * 8 * 11 + 8 + 8 + 22 + 1 + 64 * 12) * 4);
static constexpr Word ROW_A = 0x20000000, ROW_B = 0x21000000, DEVICE = 0x30000000,
    IFACE_A = 0x40000000, IFACE_B = 0x40000100, IFACE_C = 0x40000200;
struct Interface { void** table; Word id; };
static Packet* active;
static Interface interfaces[3];
static bool valid;

static BYTE owner_byte(Word offset) {
    return static_cast<BYTE>(active->owner[offset / 4] >> ((offset & 3) * 8));
}
static void set_byte(Word offset, BYTE value) {
    const Word shift = (offset & 3) * 8;
    Word& word = active->owner[offset / 4];
    word = (word & ~(0xffu << shift)) | (Word(value) << shift);
}
static void event(Word kind, Word a = 0, Word b = 0, Word c = 0, Word d = 0) {
    if (active->event_count >= active->events.size()) { valid = false; return; }
    const auto& o = active->owner;
    active->events[active->event_count++] = {kind, a, b, c, d, owner_byte(0x598), owner_byte(0x386),
        o[0x594 / 4], o[0x590 / 4], o[0x588 / 4], o[0x354 / 4], o[0x358 / 4]};
}
static void perturb() {
    if (!(active->mode & 0x80)) return;
    const Word one = 0x3f800000;
    __asm { fld dword ptr [one] }
    __asm { fadd dword ptr [one] }
    __asm { fstp st(0) }
}
static void owner_check(Word* owner) { if (owner != active->owner.data()) valid = false; }
static void __fastcall distribute(Word* owner, void*, Word delta, Word mode, Word accumulate) {
    owner_check(owner); event(0x10ba0, delta, mode, accumulate);
    if (mode == 0 && (active->mode & 1)) set_byte(0x598, 1);
    if (mode == 1 && (active->mode & 2)) set_byte(0x598, 1);
    if (mode == 1 && (active->mode & 8)) {
        owner[0x55c / 4] = reinterpret_cast<Word>(active->rows[1].data());
        owner[0x560 / 4] = active->alternate_count;
        owner[0x590 / 4] = owner[0x500 / 4];
        if (owner[0x38 / 4]) owner[0x38 / 4] = reinterpret_cast<Word>(&interfaces[1]);
    }
    perturb();
}
static void __fastcall clear(Word* owner, void*, Word selector) {
    owner_check(owner); event(0x2800, selector);
    if (active->mode & 4) owner[0x590 / 4] = owner[0x500 / 4];
    perturb();
}
static void __fastcall cascade(Word* owner, void*, Word ordinal, Word effects) {
    owner_check(owner); event(0x11130, ordinal, effects);
    if (active->mode & 0x10) set_byte(0x598, 0);
    perturb();
}
static void __fastcall recalculate(Word* owner, void*) {
    owner_check(owner); event(0xfca0); perturb();
}
static Word __fastcall interface_count(Interface* self, void*) {
    event(0xc, self->id);
    if (active->mode & 0x20) active->owner[0x38 / 4] = reinterpret_cast<Word>(&interfaces[1]);
    perturb();
    return active->interface_count;
}
static Word __fastcall interface_kind(Interface* self, Word index) {
    if (index >= active->kinds.size()) { valid = false; return 0; }
    const Word kind = active->kinds[index];
    event(0x20, self->id, index, kind);
    if ((active->mode & 0x40) && kind == 15)
        active->owner[0x38 / 4] = reinterpret_cast<Word>(&interfaces[2]);
    perturb();
    return kind;
}
static void __fastcall interface_notify(Interface* self, Word index, Word selector, Word* output) {
    if (!output) { valid = false; return; }
    event(0x1c, self->id, index, selector, *output);
    *output = 0xdeadbeef;
    perturb();
}

struct Patch {
    Word site, target;
    void* replacement;
};
static bool patch_call(BYTE* image, const Patch& p) {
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
static bool run(BYTE* image, Packet& p) {
    if (p.owner[0x560 / 4] > 8 || p.alternate_count > 8 || p.interface_count > 8 ||
        (p.owner[0x55c / 4] != ROW_A && p.owner[0x55c / 4] != ROW_B) ||
        (p.owner[0x38 / 4] != 0 && p.owner[0x38 / 4] != IFACE_A &&
         p.owner[0x38 / 4] != IFACE_B && p.owner[0x38 / 4] != IFACE_C)) return false;
    active = &p; valid = true; p.event_count = 0; p.events.fill({});
    void* table[9]{};
    table[0xc / 4] = reinterpret_cast<void*>(interface_count);
    table[0x1c / 4] = reinterpret_cast<void*>(interface_notify);
    table[0x20 / 4] = reinterpret_cast<void*>(interface_kind);
    interfaces[0] = {table, IFACE_A}; interfaces[1] = {table, IFACE_B}; interfaces[2] = {table, IFACE_C};
    const Word original_rows = p.owner[0x55c / 4], original_iface = p.owner[0x38 / 4];
    p.owner[0x55c / 4] = reinterpret_cast<Word>(p.rows[original_rows == ROW_B ? 1 : 0].data());
    if (original_iface) p.owner[0x38 / 4] = reinterpret_cast<Word>(&interfaces[original_iface == IFACE_A ? 0 : original_iface == IFACE_B ? 1 : 2]);
    for (auto& rows : p.rows) for (auto& row : rows) {
        if (row[0] < DEVICE || row[0] >= DEVICE + sizeof(p.devices) || ((row[0] - DEVICE) & 3)) return false;
        row[0] = reinterpret_cast<Word>(&p.devices[(row[0] - DEVICE) / 4]);
    }
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status; before.tags = p.stack.tags; before.st = p.stack.st;
    alignas(16) BYTE saved[512];
    __asm { fxsave saved }
    __asm { frstor before }
    void* entry = image + 0x12a40;
    Word* owner = p.owner.data();
    const Word seconds = p.seconds;
    __asm {
        push seconds
        mov ecx, owner
        call dword ptr [entry]
    }
    __asm { fnsave after }
    __asm { fxrstor saved }
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff; p.stack.st = after.st;
    const Word rows = p.owner[0x55c / 4];
    if (rows == reinterpret_cast<Word>(p.rows[0].data())) p.owner[0x55c / 4] = ROW_A;
    else if (rows == reinterpret_cast<Word>(p.rows[1].data())) p.owner[0x55c / 4] = ROW_B;
    else valid = false;
    const Word iface = p.owner[0x38 / 4];
    if (iface) {
        Word id = 0;
        for (auto& i : interfaces) if (iface == reinterpret_cast<Word>(&i)) id = i.id;
        if (!id) valid = false;
        p.owner[0x38 / 4] = id;
    }
    for (auto& rows_ : p.rows) for (auto& row : rows_) {
        const Word at = row[0], start = reinterpret_cast<Word>(p.devices.data());
        if (at < start || at >= start + sizeof(p.devices) || ((at - start) & 3)) valid = false;
        else row[0] = DEVICE + at - start;
    }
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
    const std::array<Patch, 7> patches = {{{
        0x12a7e, 0x10ba0, reinterpret_cast<void*>(distribute)},
        {0x12b1b, 0x2800, reinterpret_cast<void*>(clear)}, {0x12c04, 0x2800, reinterpret_cast<void*>(clear)},
        {0x12c37, 0x10ba0, reinterpret_cast<void*>(distribute)}, {0x12c49, 0x11130, reinterpret_cast<void*>(cascade)},
        {0x12cbb, 0xfca0, reinterpret_cast<void*>(recalculate)}, {0x12ccc, 0xfca0, reinterpret_cast<void*>(recalculate)}
    }};
    for (const auto& patch : patches) if (!patch_call(image, patch)) return 7;
    *reinterpret_cast<Word*>(image + 0x424b0) = 0x3dcccccd;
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
