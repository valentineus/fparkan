// SHA-checked x86 Control.dll +0xeb70. Intercept its two recipient calls.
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
using Owner = std::array<Word, 0x5b4 / 4>;
using Fpu = std::array<BYTE, 108>;
struct Request { Owner owner; Word config[7]; Fpu fp; };
struct Event { Word kind, ordinal, value, flag, amount, dirty, blocked, error; };
struct Response { Owner owner; Word count; Event events[2]; Word error; Fpu fp; };
static_assert(sizeof(void*) == 4 && sizeof(Event) == 32);
static_assert(sizeof(Request) == 0x5b4 + 28 + 108);
static_assert(sizeof(Response) == 0x5b4 + 4 + 64 + 4 + 108);

static Request input;
static Response output;
static Owner owner;
static BYTE* image;
static Word error_word;
static void check(bool ok) { if (!ok) std::abort(); }
static BYTE owner_byte(Word offset) { return reinterpret_cast<BYTE*>(owner.data())[offset]; }
static void set_byte(Word offset, Word value) {
    reinterpret_cast<BYTE*>(owner.data())[offset] = static_cast<BYTE>(value);
}
static void event(Word kind, Word ordinal, Word value, Word flag) {
    check(output.count < 2);
    output.events[output.count++] = {
        kind, ordinal, value, flag, owner[0x590 / 4], owner_byte(0x598), owner_byte(0x5b0), error_word};
}
static void touch_stack() {
    if (!(input.config[0] & 16)) return;
    const Word* source = input.config + 5;
    Word sink;
    __asm {
        mov eax, source
        fld dword ptr [eax]
        fchs
        fstp dword ptr [sink]
    }
}
static void __fastcall apply(Word* self, Word, Word ordinal, Word delta, Word accumulate) {
    check(self == owner.data() && ordinal == 0 && accumulate == 1);
    event(1, ordinal, delta, accumulate);
    Word flags = input.config[0];
    if (flags & 1) set_byte(0x598, input.config[1]);
    if (flags & 2) owner[0x590 / 4] = input.config[2];
    if (flags & 4) set_byte(0x5b0, input.config[3]);
    if (flags & 8) error_word = input.config[4];
    touch_stack();
}
static void __fastcall update(Word* self, Word, Word ordinal, Word effects) {
    check(self == owner.data() && ordinal == 0 && effects == 1);
    event(2, ordinal, 0, effects);
    if (input.config[0] & 32) error_word = ~input.config[4];
    touch_stack();
}
static void patch_call(Word rva, Word target, const void* hook) {
    BYTE* p = image + rva;
    int32_t old;
    std::memcpy(&old, p + 1, 4);
    check(p[0] == 0xe8 && p + 5 + old == image + target);
    DWORD protection, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    int32_t rel = static_cast<const BYTE*>(hook) - (p + 5);
    std::memcpy(p + 1, &rel, 4);
    check(VirtualProtect(p, 5, protection, &ignored) != 0);
    FlushInstructionCache(GetCurrentProcess(), p, 5);
}
static void invoke(Fpu& final) {
    alignas(16) BYTE saved[512];
    const BYTE* start = input.fp.data();
    BYTE* end = final.data();
    Word* receiver = owner.data() + 1;
    BYTE* entry = image + 0xeb70;
    __asm {
        fxsave saved
        mov eax, start
        frstor [eax]
        push receiver
        call entry
        mov eax, end
        fnsave [eax]
        fxrstor saved
    }
}
static bool run() {
    uint16_t cw;
    std::memcpy(&cw, input.fp.data(), 2);
    if (cw != 0x007f || input.config[0] > 63) return false;
    owner = input.owner; error_word = input.config[6]; output = {};
    Fpu final{};
    invoke(final);
    output.owner = owner; output.error = error_word;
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
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    patch_call(0xeb95, 0x10f30, reinterpret_cast<const void*>(&apply));
    patch_call(0xebaa, 0x11220, reinterpret_cast<const void*>(&update));
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    for (;;) {
        size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n) return std::ferror(stdin) ? 4 : 0;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
