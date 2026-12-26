// MSVC x86, /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG Effect.dll and --vectors. Binary packets use stdin/stdout.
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
constexpr Word arena_size = 0x440;
constexpr Word instance[] = {0x100, 0x250};
constexpr Word document[] = {0x3a0, 0x3e0};
constexpr Word entries = 0xe0;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Memory = std::array<BYTE, arena_size>;

struct Input {
    Word operation, count, serial, scale, ordering, sw, tw, mxcsr;
    Registers registers;
    Memory memory;
};
struct Output {
    Word result, cw, sw, tw, mxcsr;
    Registers registers;
    Memory memory;
};
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(Input) == 1200 && sizeof(Output) == 1188 && sizeof(X87Image) == 108);

static Word read(const Memory& memory, Word address) {
    Word value;
    std::memcpy(&value, memory.data() + address, sizeof(value));
    return value;
}

static void write(Memory& memory, Word address, Word value) {
    std::memcpy(memory.data() + address, &value, sizeof(value));
}

static bool valid_scale(Word scale) {
    constexpr Word supported[] = {0x138, 0x144, 0x150, 0x1e4, 0x288, 0x294,
                                 0x2a0, 0x334, 0x3d0, 0x410, 0x420};
    for (Word address : supported) if (scale == address) return true;
    return false;
}

static bool run(const BYTE* effect, const Input& in, Output& out) {
    if (in.operation > 2 || in.count > 2 || in.ordering > 3 || in.sw > 0xffff ||
        in.tw > 0xffff || (in.mxcsr != 0x1f80 && in.mxcsr != 0x1fa0) ||
        (in.operation == 1 && in.scale && !valid_scale(in.scale))) return false;
    if (in.operation == 1 && !in.scale) {
        for (Word i = 0; i < in.count; ++i)
            if (read(in.memory, instance[(in.ordering >> i) & 1] + 0x10) == in.serial) return false;
    }
    const unsigned top = (in.sw >> 11) & 7;
    if (((in.tw >> (((top - 1) & 7) * 2)) & 3) != 3) return false;

    alignas(16) Memory memory = in.memory;
    const Word base = reinterpret_cast<Word>(memory.data());
    const std::array<std::array<Word, 2>, 5> references{{
        {0x48, entries}, {entries, instance[in.ordering & 1]},
        {entries + 4, instance[(in.ordering >> 1) & 1]},
        {instance[0] + 4, document[0]}, {instance[1] + 4, document[1]},
    }};
    for (const auto& reference : references) write(memory, reference[0], base + reference[1]);
    write(memory, 0x4c, in.count);

    using Lookup = Word (__thiscall*)(BYTE*, Word);
    using Scale = Word (__stdcall*)(BYTE*, Word, const BYTE*);
    using Derive = Word (__thiscall*)(BYTE*);
    X87Image initial{0x007f, in.sw, in.tw, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word mxcsr = in.mxcsr;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr mxcsr }
    Word result;
    switch (in.operation) {
    case 0:
        result = reinterpret_cast<Lookup>(effect + 0x6390)(memory.data(), in.serial);
        break;
    case 1:
        result = reinterpret_cast<Scale>(effect + 0x47d0)(
            memory.data(), in.serial, in.scale ? memory.data() + in.scale : nullptr);
        break;
    case 2:
        result = reinterpret_cast<Derive>(effect + 0x7c90)(memory.data() + instance[in.serial & 1]);
        break;
    default:
        std::abort();
    }
    __asm { fnsave after }
    Word final_mxcsr;
    __asm { stmxcsr final_mxcsr }
    __asm { fxrstor saved }

    for (const auto& reference : references) {
        if (read(memory, reference[0]) != base + reference[1]) return false;
        write(memory, reference[0], read(in.memory, reference[0]));
    }
    if (result && (result < base || result - base >= arena_size)) return false;
    out = {result ? result - base : 0, after.cw & 0xffff, after.sw & 0xffff,
           after.tw & 0xffff, final_mxcsr, after.registers, memory};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--vectors") != 0) return 2;
    const auto image = reinterpret_cast<const BYTE*>(map_gog_image(argv[1], 163840, {
        0x38,0x6a,0x3e,0x8d,0xb1,0xce,0x23,0xf6,0x19,0x57,0x82,0x5d,0x63,0x3c,0x7d,0xae,
        0x1e,0xd4,0x0c,0x25,0xca,0xb0,0xcf,0x10,0xa5,0x34,0x38,0x5f,0xd7,0xce,0xe7,0x89}));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input in;
        const auto size = std::fread(&in, 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output out{};
        if (size != sizeof(in) || !run(image, in, out) ||
            std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
}
