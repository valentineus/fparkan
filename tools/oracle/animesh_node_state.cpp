// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked AniMesh.dll. Binary packets use stdin/stdout.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct Fields { Word stage, type1; };
struct Input {
    std::array<Fields, 2> nodes;
    Word ordinal, operation, selector, value, stack_mode;
};
struct Output {
    Word result;
    std::array<Fields, 2> nodes;
    Word control, status, tags, mxcsr;
    Registers registers;
};
struct FloatState {
    Word control, status, tags, pointers[4];
    Registers registers;
    Word mxcsr;
};
static_assert(sizeof(Input) == 36 && sizeof(Output) == 116 && offsetof(FloatState, mxcsr) == 108);

static Word invoke(const BYTE* entry, Word* mesh, Word ordinal, Word operation, Word selector,
                   Word value, FloatState* state) {
    alignas(16) BYTE saved[512];
    Word result;
    __asm {
        fxsave saved
        mov eax, state
        frstor [eax]
        ldmxcsr [eax+108]
        push value
        cmp operation, 0
        je stage_args
        push selector
    stage_args:
        push ordinal
        push mesh
        call entry
        mov result, eax
        mov eax, state
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    return result;
}

static bool run(const BYTE* image, const Input& input, Output& output) {
    constexpr unsigned stage = 0x1c / 4, type1 = 0x124 / 4;
    constexpr Word sw[] = {0, 0x3022, 0}, tw[] = {0xffff, 0x0fff, 0};
    const Word offset = input.ordinal * 0x130u;
    const Word slot = offset / 0x130u;
    if (input.operation > 1 || input.stack_mode >= std::size(sw) ||
        ((input.operation == 0 || input.selector == 0x200) &&
         (offset % 0x130u != 0 || slot >= 2))) return false;
    std::array<std::array<Word, 0x130 / 4>, 2> nodes{};
    for (unsigned i = 0; i < nodes.size(); ++i) {
        auto& node = nodes[i];
        for (unsigned j = 0; j < node.size(); ++j) node[j] = 0x57000000 + 0x100 * i + j;
        node[stage] = input.nodes[i].stage;
        node[type1] = input.nodes[i].type1;
    }
    std::array<Word, 0x200 / 4> mesh{};
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(nodes.data());
    mesh[0x1ac / 4] = 2;
    const auto mesh_before = mesh;
    auto expected = nodes;
    FloatState fp{};
    fp.control = 0x007f;
    fp.status = sw[input.stack_mode];
    fp.tags = tw[input.stack_mode];
    fp.mxcsr = 0x1f80;
    for (unsigned i = 0; i < fp.registers.size(); ++i) {
        fp.registers[i][7] = static_cast<BYTE>(0x80 + i);
        fp.registers[i][8] = 0xff;
        fp.registers[i][9] = 0x3f;
    }
    const auto result = invoke(image + (input.operation == 0 ? 0x5810 : 0x5750), mesh.data(),
                               input.ordinal, input.operation, input.selector, input.value, &fp);
    if (input.operation == 0) {
        output.result = result;
        expected[slot][stage] = input.value;
    } else if (input.selector == 0x200) {
        expected[slot][type1] = nodes[slot][type1];
    }
    for (unsigned i = 0; i < nodes.size(); ++i)
        output.nodes[i] = {nodes[i][stage], nodes[i][type1]};
    output.control = fp.control & 0xffff;
    output.status = fp.status & 0xffff;
    output.tags = fp.tags & 0xffff;
    output.mxcsr = fp.mxcsr;
    output.registers = fp.registers;
    return mesh == mesh_before && nodes == expected;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    const auto image = reinterpret_cast<const BYTE*>(module);
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
