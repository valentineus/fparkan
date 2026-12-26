// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked Control.dll. Binary packets use stdin/stdout.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Bytes = std::array<BYTE, 0x48>;

struct Input {
    Word operation, first, second, scalar0, scalar1, count;
    Bytes bytes;
};
struct Output { Word result; Bytes bytes; };
static_assert(sizeof(Input) == 96 && sizeof(Output) == 76);

using Lookup = Word (__thiscall*)(Word*, Word);
using Initialize = BYTE* (__thiscall*)(BYTE*, Word);
using PairValues = BYTE* (__thiscall*)(BYTE*, Word, Word);
using Copy = BYTE* (__thiscall*)(BYTE*, const BYTE*);

static bool lookup(const BYTE* image, const Input& input, Output& output) {
    std::array<Word, 0x48 / 4> entries;
    const bool in_range = input.first < input.count;
    const Word slot = (input.first * 4u) / 4u;
    if (in_range && slot >= entries.size()) return false;
    std::memcpy(entries.data(), input.bytes.data(), input.bytes.size());
    std::array<Word, 10> table{};
    table[2] = input.count;
    table[9] = in_range ? reinterpret_cast<Word>(entries.data()) : 0;
    const auto original = table;
    output.result = reinterpret_cast<Lookup>(image + 0xa200)(table.data(), input.first);
    output.bytes = input.bytes;
    return table == original && std::memcmp(entries.data(), input.bytes.data(), input.bytes.size()) == 0;
}

static bool run(const BYTE* image, const Input& input, Output& output) {
    constexpr Word guard = 0xbadc0ffe;
    struct Buffer { Word before; Bytes bytes; Word after; };
    Buffer memory{guard, input.bytes, guard};
    BYTE* const start = memory.bytes.data();
    const Word max_word_offset = static_cast<Word>(memory.bytes.size() - 2 * sizeof(Word));
    BYTE* target = start;
    BYTE* result = nullptr;
    switch (input.operation) {
    case 0:
        return lookup(image, input, output);
    case 1:
        result = reinterpret_cast<Initialize>(image + 0x129f0)(target, input.scalar0);
        break;
    case 2:
        if (input.first > max_word_offset) return false;
        target = start + input.first;
        result = reinterpret_cast<PairValues>(image + 0x125f0)(target, input.scalar0, input.scalar1);
        break;
    case 3:
    case 4: {
        const bool triple = input.operation == 4;
        const Word last = max_word_offset - (triple ? 4 : 0);
        if (input.first > last || input.second > last) return false;
        target = start + input.first;
        const auto function = reinterpret_cast<Copy>(image + (triple ? 0x12630 : 0x12610));
        result = function(target, start + input.second);
        break;
    }
    default:
        return false;
    }
    output.result = static_cast<Word>(target - start);
    output.bytes = memory.bytes;
    return result == target && memory.before == guard && memory.after == guard;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e}));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
