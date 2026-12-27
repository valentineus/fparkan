// SHA-checked x86 Control.dll +0xff00. All virtual receivers are bounded fixtures.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Owner = std::array<Word, 0x564 / 4>;
using Record = std::array<Word, 0x3c / 4>;
using Fpu = std::array<BYTE, 108>;
struct Request {
    Owner owner;
    Record record;
    Word scene_id, position[4], sector, capacity[2], mutation, mutation_value;
    Fpu fp;
};
struct Event { Word kind, receiver, argument, extra, remaining; };
struct Response {
    Owner owner;
    Record record;
    Word count;
    std::array<Event, 5> events;
    Fpu fp;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == (0x564 + 0x3c) + 10 * 4 + 108);
static_assert(sizeof(Response) == (0x564 + 0x3c) + 4 + 5 * 20 + 108);

static Request input;
static Response output;
static Owner owner;
static Record record;
static Word scene_table[10], shield_table[16];
static Word scene[1], shields[2][1];
static constexpr Word Scene = 3;
static void check(bool ok) { if (!ok) std::abort(); }
static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word identity(Word p) {
    if (!p) return 0;
    if (p == address(scene)) return Scene;
    for (Word i = 0; i < 2; ++i) if (p == address(shields[i])) return i + 1;
    std::abort();
}
static Word pointer(Word id) {
    if (!id) return 0;
    if (id == Scene) return address(scene);
    check(id <= 2);
    return address(shields[id - 1]);
}
static void event(Word kind, Word* receiver, Word argument, Word extra = 0) {
    check(output.count < output.events.size());
    output.events[output.count++] = {kind, identity(address(receiver)), argument, extra, record[0x34 / 4]};
}
static void switch_shield() {
    const Word id = identity(owner[0x38 / 4]);
    check(id == 1 || id == 2);
    owner[0x38 / 4] = pointer(3 - id);
}
static Word __fastcall scene_id(Word* self, Word) {
    check(self == scene);
    event(1, self, 0);
    if (input.mutation & 1) switch_shield();
    if (input.mutation & 16) record[0x0c / 4] = input.mutation_value;
    if (input.mutation & 32) owner[0x560 / 4] = input.mutation_value;
    return input.scene_id;
}
static void __fastcall position(Word* self, Word selector, Word* out) {
    check(identity(address(self)) <= 2 && selector == 2 && out);
    event(2, self, selector);
    if (input.mutation & 2) switch_shield();
    if (input.mutation & 64) record[0x1c / 4] = input.mutation_value;
    std::memcpy(out, input.position, sizeof(input.position));
}
static Word __fastcall sector(Word* self, Word, Word selector) {
    check(identity(address(self)) <= 2 && selector == 0);
    event(3, self, selector);
    if (input.mutation & 4) switch_shield();
    return input.sector;
}
static const Word* __fastcall capacity_event(Word* self, Word sector_id) {
    check(identity(address(self)) <= 2);
    event(4, self, sector_id);
    if (input.mutation & 8) switch_shield();
    if (input.mutation & 128) record[0x34 / 4] = input.mutation_value;
    return input.capacity;
}
// Return the supplied binary64 as an x87 value, without a compiler float cast.
static __declspec(naked) void __fastcall capacity() {
    __asm {
        call capacity_event
        fld qword ptr [eax]
        ret
    }
}
static void __fastcall adjust(Word* self, Word sector_id, Word unused) {
    check(identity(address(self)) <= 2);
    event(5, self, sector_id, unused);
}
static void invoke(BYTE* image, const Fpu& initial, Fpu& final) {
    alignas(16) BYTE saved[512];
    const BYTE* start = initial.data();
    BYTE* end = final.data();
    Word* self = owner.data();
    Word* arg = record.data();
    BYTE* entry = image + 0xff00;
    __asm {
        fxsave saved
        mov eax, start
        frstor [eax]
        push arg
        mov ecx, self
        call entry
        mov eax, end
        fnsave [eax]
        fxrstor saved
    }
}
static bool run(BYTE* image) {
    if (input.owner[0x1c / 4] != Scene || input.owner[0x38 / 4] > 2) return false;
    uint16_t cw;
    std::memcpy(&cw, input.fp.data(), sizeof(cw));
    if (cw != 0x007f) return false;
    owner = input.owner;
    record = input.record;
    owner[0x1c / 4] = pointer(Scene);
    owner[0x38 / 4] = pointer(owner[0x38 / 4]);
    output = {};
    Fpu final{};
    invoke(image, input.fp, final);
    output.owner = owner;
    output.owner[0x1c / 4] = identity(owner[0x1c / 4]);
    output.owner[0x38 / 4] = identity(owner[0x38 / 4]);
    output.record = record;
    // Normalize the instruction and data pointers in the FNSAVE image.
    std::memcpy(output.fp.data(), final.data(), 2);
    std::memcpy(output.fp.data() + 4, final.data() + 4, 2);
    std::memcpy(output.fp.data() + 8, final.data() + 8, 2);
    std::memcpy(output.fp.data() + 28, final.data() + 28, 80);
    return true;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    scene_table[0x24 / 4] = address(reinterpret_cast<void*>(&scene_id));
    shield_table[0x30 / 4] = address(reinterpret_cast<void*>(&position));
    shield_table[0x34 / 4] = address(reinterpret_cast<void*>(&sector));
    shield_table[0x38 / 4] = address(reinterpret_cast<void*>(&capacity));
    shield_table[0x3c / 4] = address(reinterpret_cast<void*>(&adjust));
    scene[0] = address(scene_table);
    for (auto& shield : shields) shield[0] = address(shield_table);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    for (;;) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n) return std::ferror(stdin) ? 4 : 0;
        if (n != sizeof(input) || !run(image)) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
