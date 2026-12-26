// AniMesh.dll RVAs 0xaef0 and 0xc3b0, with full x87 and backing snapshots.
// Build x86 with /std:c++20 /EHsc /W4 /WX /Od /MT /arch:IA32.
// argv[1] is the GOG AniMesh.dll. Requests and snapshots use binary stdin/stdout.
#include "gog_animesh.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned memory_size = 160, corners_at = 16;
struct Input {
    Word operation, eax, point, control, status, tags, mxcsr;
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
static_assert(sizeof(void*) == 4 && sizeof(Input) == 268 && sizeof(Output) == 260);
static_assert(offsetof(FloatState, mxcsr) == 108);

static Word call_bounds(const BYTE* entry, Word operation, Word seed, BYTE* corners,
                        BYTE* point, FloatState* fp) {
    alignas(16) BYTE saved[512];
    Word result;
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        cmp operation, 0
        jne expand
        mov ecx, point
        // The caller's EAX is deliberately seeded after loading the FP state.
        mov eax, seed
        jmp invoke
    expand:
        mov ecx, corners
        push point
        mov eax, seed
    invoke:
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
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    const auto* base = reinterpret_cast<const BYTE*>(module);
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        if (size != sizeof(input) || input.operation > 1 || input.point > memory_size - 12 ||
            input.control != 0x007f || (input.mxcsr & ~0xffffu)) return 5;
        FloatState fp{input.control, input.status, input.tags, {}, {}, input.mxcsr};
        std::memcpy(fp.registers, input.registers, sizeof(fp.registers));
        Output output{};
        output.eax = call_bounds(base + (input.operation ? 0xc3b0 : 0xaef0), input.operation,
                                 input.eax, input.memory + corners_at, input.memory + input.point, &fp);
        output.control = fp.control & 0xffff;
        output.status = fp.status & 0xffff;
        output.tags = fp.tags & 0xffff;
        output.mxcsr = fp.mxcsr;
        std::memcpy(output.registers, fp.registers, sizeof(output.registers));
        std::memcpy(output.memory, input.memory, sizeof(output.memory));
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
}
