// Ngi32.dll FastProc +0x78, with an aligned matrix and possibly overlapping
// source and destination ranges. Build for x86 with /W4 /WX /MT.
#include "gog_animesh.h"
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
struct Input {
    W dst, matrix, src, stride, count, passes, mxcsr, control, status, tags;
    BYTE registers[80], memory[256];
};
struct Output {
    W eax, mxcsr, control, status, tags;
    BYTE registers[80], memory[256];
};
struct FloatState {
    W control, status, tags, pointers[4];
    BYTE registers[80];
    W mxcsr;
};
static_assert(sizeof(void*) == 4 && sizeof(Input) == 376 && sizeof(Output) == 356);
static_assert(offsetof(FloatState, mxcsr) == 108);

static bool valid(const Input& in) {
    if (in.control != 0x007f || (in.mxcsr & ~0xffffu) || (in.mxcsr & 0x1f80) != 0x1f80
        || in.count > 8 || in.passes == 0 || in.passes > 3) return false;
    if (!in.count) return true;
    if ((in.matrix & 15) || in.matrix > sizeof(in.memory) - 48) return false;
    W dst = in.dst, src = in.src;
    for (W i = 0; i < in.count; ++i) {
        if (dst > sizeof(in.memory) - 12 || src > sizeof(in.memory) - 12) return false;
        dst += in.stride;
        src += in.stride;
    }
    return true;
}

static void run(const BYTE* entry, const Input& in, Output& out) {
    alignas(16) BYTE memory[sizeof(in.memory)];
    std::memcpy(memory, in.memory, sizeof(memory));
    const W base = reinterpret_cast<W>(memory);
    const W dst = base + in.dst, matrix = base + in.matrix, src = base + in.src;
    const W stride = in.stride, count = in.count, passes = in.passes;
    FloatState state{in.control, in.status, in.tags, {}, {}, in.mxcsr};
    std::memcpy(state.registers, in.registers, sizeof(state.registers));
    alignas(16) BYTE host[512];
    W eax_result;
    __asm {
        fxsave host
        lea eax, state
        frstor [eax]
        ldmxcsr [eax+108]
        mov esi, passes
    again:
        push count
        push stride
        push src
        mov edx, matrix
        mov ecx, dst
        call entry
        mov eax_result, eax
        dec esi
        jnz again
        lea eax, state
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor host
    }
    out.eax = eax_result;
    out.mxcsr = state.mxcsr;
    out.control = state.control & 0xffff;
    out.status = state.status & 0xffff;
    out.tags = state.tags & 0xffff;
    std::memcpy(out.registers, state.registers, sizeof(out.registers));
    std::memcpy(out.memory, memory, sizeof(out.memory));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!mesh || !ngi) return 3;
    const auto base = reinterpret_cast<const BYTE*>(mesh);
    const W table = *reinterpret_cast<const W*>(base + 0x200f4);
    if (!table || *reinterpret_cast<const W*>(table + 0x18) != reinterpret_cast<W>(ngi + 0x23fc0)
        || *reinterpret_cast<const W*>(table + 0x78) != reinterpret_cast<W>(ngi + 0x1d280)) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        Input in;
        const auto n = std::fread(&in, 1, sizeof(in), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(in) || !valid(in)) return 6;
        Output out{};
        run(ngi + 0x1d280, in, out);
        if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 7;
    }
}
