// Compare the same live-stack XY length in ArealMap.dll and Behavior.dll.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Length = void (__fastcall*)(const Word*);

struct Input {
    std::array<Word, 3> vector;
    Word control, status, tags;
    Registers registers;
};

struct Result {
    Word control, status, tags;
    Registers registers;

    bool operator==(const Result&) const = default;
};

struct X87Image {
    Word control, status, tags, pointers[4];
    Registers registers;
};

static_assert(sizeof(void*) == 4 && sizeof(Input) == 104 && sizeof(Result) == 92 && sizeof(X87Image) == 108);

static Result replay(Length procedure, const Input& input) {
    const Word* const vector = input.vector.data();
    const X87Image before{input.control, input.status, input.tags, {}, input.registers};
    X87Image after{};
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        frstor before
        mov ecx, vector
        mov eax, procedure
        call eax
        fnsave after
        fxrstor saved
    }
    return {after.control & 0xffff, after.status & 0xffff, after.tags & 0xffff, after.registers};
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    constexpr std::array<BYTE, 32> arealmap_sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea,
    };
    constexpr std::array<BYTE, 32> behavior_sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99,
    };
    const auto* area = reinterpret_cast<const BYTE*>(map_gog_image(argv[1], 294912, arealmap_sha));
    const auto* behavior = reinterpret_cast<const BYTE*>(map_gog_image(argv[2], 446464, behavior_sha));
    if (!area || !behavior) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    const auto area_length = reinterpret_cast<Length>(area + 0x17660);
    const auto behavior_length = reinterpret_cast<Length>(behavior + 0x20f70);
    Input input{};
    size_t bytes;
    while ((bytes = std::fread(&input, 1, sizeof(input), stdin)) != 0) {
        if (bytes != sizeof(input) || input.control != 0x007f || input.status > 0xffff || input.tags > 0xffff) return 5;
        const Result original = replay(area_length, input);
        if (original != replay(behavior_length, input) || original.control != input.control) return 6;
        if (std::fwrite(&original, sizeof(original), 1, stdout) != 1) return 7;
    }
    return std::ferror(stdin) ? 5 : 0;
}
