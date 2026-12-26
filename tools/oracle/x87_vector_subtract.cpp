// Build with MSVC x86 /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the verified GOG AniMesh.dll and --vectors. Packets use stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Memory = std::array<BYTE, 64>;
using Subtract = BYTE* (__fastcall*)(BYTE*, const BYTE*, const BYTE*);

struct Input {
    Word destination, left, right, status, tags;
    Registers registers;
    Memory memory;
};

struct Output {
    Word destination, status, tags;
    Registers registers;
    Memory memory;
};

struct X87Image {
    Word control, status, tags, pointers[4];
    Registers registers;
};

static_assert(sizeof(Input) == 164 && sizeof(Output) == 156 && sizeof(X87Image) == 108);

static bool run(Subtract subtract, const Input& input, Output& output) {
    if (input.destination > input.memory.size() - 12 || input.left > input.memory.size() - 12 ||
        input.right > input.memory.size() - 12 || input.status > 0xffff || input.tags > 0xffff)
        return false;
    Memory memory = input.memory;
    BYTE* const destination = memory.data() + input.destination;
    const BYTE* const left = memory.data() + input.left;
    const BYTE* const right = memory.data() + input.right;
    alignas(16) BYTE saved[512];
    const X87Image before{0x007f, input.status, input.tags, {}, input.registers};
    X87Image after{};
    Word csr_before, csr_after;
    __asm { stmxcsr csr_before }
    __asm { fxsave saved }
    __asm { frstor before }
    const BYTE* const result = subtract(destination, left, right);
    __asm { fnsave after }
    __asm { stmxcsr csr_after }
    __asm { fxrstor saved }

    if (result != destination || (after.control & 0xffff) != before.control || csr_before != csr_after)
        return false;
    output = {input.destination, after.status & 0xffff, after.tags & 0xffff, after.registers, memory};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--vectors")) return 2;
    if (!load_gog_animesh_image(argv[1])) return 3;
    struct Copy { const wchar_t* module; Word rva; };
    constexpr Copy copies[] = {
        {L"Control.dll", 0x5bb0}, {L"Effect.dll", 0x1ed0},
        {L"AniMesh.dll", 0x12c80}, {L"Terrain.dll", 0x12bd0},
    };
    std::array<Subtract, std::size(copies)> functions{};
    for (std::size_t i = 0; i < functions.size(); ++i) {
        const auto* image = reinterpret_cast<const BYTE*>(GetModuleHandleW(copies[i].module));
        if (!image) return 3;
        functions[i] = reinterpret_cast<Subtract>(image + copies[i].rva);
    }
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 4;
    Input input{};
    std::size_t read;
    while ((read = std::fread(&input, 1, sizeof(input), stdin)) != 0) {
        if (read != sizeof(input)) return 5;
        Output expected{}, other{};
        if (!run(functions[0], input, expected)) return 6;
        for (std::size_t i = 1; i < functions.size(); ++i) {
            if (!run(functions[i], input, other) || expected.destination != other.destination ||
                expected.status != other.status || expected.tags != other.tags ||
                expected.registers != other.registers || expected.memory != other.memory) {
                std::fprintf(stderr, "x87 vector subtraction mismatch at RVA 0x%lx\n",
                             static_cast<unsigned long>(copies[i].rva));
                return 7;
            }
        }
        if (std::fwrite(&expected, sizeof(expected), 1, stdout) != 1) return 8;
    }
    return std::ferror(stdin) ? 5 : 0;
}
