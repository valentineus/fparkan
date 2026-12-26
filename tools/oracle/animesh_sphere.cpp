// AniMesh.dll RVA 0x14580, with the loaded Ngi32 FastProc dispatch.
// Build in an x86 Native Tools prompt with /std:c++20 /EHsc /W4 /WX /Od /MT.
// argv[1] is the GOG AniMesh.dll. Requests and snapshots use binary stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned memory_size = 0x1e0;
constexpr unsigned sphere_at = 0x114, root_at = 0x164;
struct Input {
    Word mode, output, control, status, tags, mxcsr;
    BYTE registers[80];
    alignas(4) BYTE memory[memory_size];
};
struct Output {
    Word eax, control, status, tags, mxcsr;
    BYTE registers[80], memory[memory_size];
};
struct FloatState {
    Word control, status, tags, pointers[4];
    BYTE registers[80];
    Word mxcsr;
};
static_assert(sizeof(void*) == 4 && sizeof(Input) == 584 && sizeof(Output) == 580);
static_assert(offsetof(FloatState, mxcsr) == 108);

static Word call_sphere(const BYTE* entry, BYTE* self, Word mode, BYTE* output, FloatState* fp) {
    alignas(16) BYTE saved[512];
    Word result;
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        push output
        push mode
        push self
        call entry
        mov result, eax
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    const HMODULE ngi = GetModuleHandleW(L"Ngi32.dll");
    if (!module || !ngi) return 3;
    const auto* base = reinterpret_cast<const BYTE*>(module);
    const auto table = *reinterpret_cast<const Word*>(base + 0x200f4);
    const auto transform = *reinterpret_cast<const Word*>(table + 0x18);
    if (transform != reinterpret_cast<Word>(ngi) + 0x23fc0) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        if (size != sizeof(input) || input.output > memory_size - 16 ||
            input.control != 0x007f || (input.mxcsr & ~0xffffu)) return 6;
        FloatState fp{input.control, input.status, input.tags, {}, {}, input.mxcsr};
        std::memcpy(fp.registers, input.registers, sizeof(fp.registers));
        Output output{};
        output.eax = call_sphere(base + 0x14580, input.memory + sphere_at - 0x110,
                                 input.mode, input.memory + input.output, &fp);
        output.control = fp.control & 0xffff;
        output.status = fp.status & 0xffff;
        output.tags = fp.tags & 0xffff;
        output.mxcsr = fp.mxcsr;
        std::memcpy(output.registers, fp.registers, sizeof(output.registers));
        std::memcpy(output.memory, input.memory, sizeof(output.memory));
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
