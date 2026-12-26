// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked Control.dll or Terrain.dll. Packets use stdin/stdout.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <filesystem>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;

struct Input { Word low, high, mode, error; };
struct Output {
    Word error, cw, sw, tw, mxcsr;
    Registers rounded;
    Word integer_low, integer_high, after_cw, after_sw, after_tw;
    Registers popped;
};
struct X87Image {
    Word cw, sw, tw, pointers[4];
    Registers registers;
};
static_assert(sizeof(Input) == 16 && sizeof(Output) == 200 && sizeof(X87Image) == 108);

struct Module {
    const wchar_t* name;
    DWORD size;
    const char* hash;
    Word ceil, errno_address, matherr_address;
};
static constexpr Module modules[] = {
    {L"Control.dll", 299008, "bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e",
     0x3338a, 0x4957c, 0x41390},
    {L"Terrain.dll", 499712, "af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead",
     0x58b24, 0x73b9c, 0x71230},
};

static HMODULE map_checked(const wchar_t* path, const Module& selected) {
    const auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
    std::array<BYTE, 32> digest{};
    for (unsigned i = 0; i < digest.size(); ++i) {
        const char* pair = selected.hash + 2 * i;
        digest[i] = static_cast<BYTE>(digit(pair[0]) * 16 + digit(pair[1]));
    }
    return map_gog_image(path, selected.size, digest);
}

static void invoke(const BYTE* entry, const Input* packet, const X87Image* before,
                   X87Image* rounded, X87Image* popped, std::uint64_t* integer, Word* observed_csr) {
    const Word csr = 0x1f80;
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        mov eax, before
        frstor [eax]
        ldmxcsr csr
        mov eax, packet
        push dword ptr [eax+4]
        push dword ptr [eax]
        call entry
        add esp, 8
        mov eax, observed_csr
        stmxcsr [eax]
        mov eax, rounded
        fnsave [eax]
        frstor [eax]
        mov eax, integer
        fistp qword ptr [eax]
        mov eax, popped
        fnsave [eax]
        fxrstor saved
    }
}

static bool run(BYTE* image, const Module& selected, const Input& input, Output& output) {
    // Match the public X87Stack entry with empty, live, and full stacks.
    constexpr Word sw[] = {0, 0x120, 0x4020, 0x3022, 0x3800, 0, 0x4501};
    constexpr Word tw[] = {0xffff, 0xffff, 0xffff, 0x0fff, 0x3fff, 0, 0xffff};
    if (input.mode >= std::size(sw)) return false;
    X87Image before{};
    before.cw = 0x007f;
    before.sw = sw[input.mode];
    before.tw = tw[input.mode];
    for (unsigned i = 0; i < before.registers.size(); ++i) {
        before.registers[i][7] = static_cast<BYTE>(0x80 + i);
        before.registers[i][8] = 0xff;
        before.registers[i][9] = 0x3f;
    }
    X87Image rounded{}, popped{};
    std::uint64_t integer{};
    auto& error = *reinterpret_cast<Word*>(image + selected.errno_address);
    error = input.error;
    invoke(image + selected.ceil, &input, &before, &rounded, &popped, &integer, &output.mxcsr);
    output.error = error;
    output.cw = rounded.cw & 0xffff;
    output.sw = rounded.sw & 0xffff;
    output.tw = rounded.tw & 0xffff;
    output.rounded = rounded.registers;
    output.integer_low = static_cast<Word>(integer);
    output.integer_high = static_cast<Word>(integer >> 32);
    output.after_cw = popped.cw & 0xffff;
    output.after_sw = popped.sw & 0xffff;
    output.after_tw = popped.tw & 0xffff;
    output.popped = popped.registers;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const std::filesystem::path filename = std::filesystem::path(argv[1]).filename();
    const Module* selected = nullptr;
    for (const auto& module : modules)
        if (_wcsicmp(filename.c_str(), module.name) == 0) selected = &module;
    if (!selected) return 2;
    auto* image = reinterpret_cast<BYTE*>(map_checked(argv[1], *selected));
    if (!image || *reinterpret_cast<const Word*>(image + selected->matherr_address) != 0x2694) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(image, *selected, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
