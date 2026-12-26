// MSVC x86 /std:c++17 /EHsc /W4 /WX /Od /MT /arch:IA32.
// Effect.dll +0x108c0 with a bounded command, descriptor and material cache.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word arena = 0x900, manager = 0x100, command = 0x200, alternate = 0x480, rows = 0x700;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Memory = std::array<BYTE, arena>;
struct Input { std::array<Word, 12> header; Registers registers; Memory memory; };
struct Output { std::array<Word, 8> header; Registers registers; std::array<BYTE, 16> padding;
    std::array<BYTE, 64> event, scratch; Memory memory; };
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(Input) == 2432 && sizeof(Output) == 2560 && sizeof(X87Image) == 108);

static Word read(const Memory& mem, Word at) {
    Word value;
    std::memcpy(&value, mem.data() + at, 4);
    return value;
}
static void write(Memory& mem, Word at, Word value) { std::memcpy(mem.data() + at, &value, 4); }
struct Context { const Input* in; Memory* mem; Output* out; Word base; };
static Context* context;
static Word __stdcall wear(Word*, const char* text) {
    auto& c = *context;
    auto& out = *c.out;
    if (++out.header[4] != 1) return 0;
    out.header[5] = read(*c.mem, manager + 0x7c);
    std::memcpy(out.event.data(), text, 64);
    const Word action = c.in->header[0];
    if (action & 1) write(*c.mem, command + 0x18, c.base + alternate);
    if (action & 2) {
        const Word desc = read(*c.mem, command + 0x18) - c.base;
        (*c.mem)[desc + 0x88] = 'Z';
    }
    if (action & 4) {
        const Word one = 0x3f800000;
        Word scratch;
        __asm { fld one }
        __asm { fstp scratch }
    }
    if (action & 8) {
        Word csr;
        __asm { stmxcsr csr }
        csr |= 0x20;
        __asm { ldmxcsr csr }
    }
    if (action & 16) write(*c.mem, command + 0xfc, c.base + alternate);
    if (action & 32) {
        const Word desc = read(*c.mem, command + 0xfc) - c.base;
        write(*c.mem, desc + 0xc8, c.in->header[4]);
    }
    return 0x1234abcd;
}

static bool run(const BYTE* effect, const Input& in, Output& out) {
    const auto& h = in.header;
    if (h[0] > 63 || h[1] > 0xffff || h[2] > 0xffff ||
        ((h[3] & ~0x3fu) != 0x1f80 && (h[3] & ~0x3fu) != 0x9f80)) return false;
    const Word desc = read(in.memory, command + 0x18);
    const Word divisor_desc = read(in.memory, command + 0xfc);
    if (desc != 0x380 || (divisor_desc != desc && divisor_desc != alternate) ||
        alternate > arena - 0xcc || desc > arena - 0xcc ||
        read(in.memory, manager + 0x7c) > 1 || read(in.memory, manager + 0x80) != 4) return false;
    for (Word at : {desc, alternate}) {
        if (!std::memchr(in.memory.data() + at + 0x88, 0, 32) ||
            !std::memchr(in.memory.data() + at + 0xa8, 0, 32)) return false;
    }
    if (read(in.memory, manager + 0x7c) &&
        (!std::memchr(in.memory.data() + rows, 0, 32) ||
         !std::memchr(in.memory.data() + rows + 32, 0, 32))) return false;
    alignas(16) Memory mem = in.memory;
    const Word base = reinterpret_cast<Word>(mem.data());
    std::array<void*, 8> table{};
    table[7] = reinterpret_cast<void*>(&wear);
    void** provider = table.data();
    write(mem, command + 0x18, base + desc);
    write(mem, command + 0xfc, base + divisor_desc);
    write(mem, manager + 0x10, reinterpret_cast<Word>(&provider));
    write(mem, manager + 0x78, base + rows);
    auto* scratch = const_cast<BYTE*>(effect) + 0x23b70;
    std::memset(scratch, 0xa5, 64);
    out = {};
    Context c{&in, &mem, &out, base};
    context = &c;
    X87Image initial{0x007f, h[1], h[2], {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word csr = h[3];
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr csr }
    using Init = void (__fastcall*)(Word*, Word*, Word*);
        reinterpret_cast<Init>(const_cast<BYTE*>(effect) + 0x108c0)(
        reinterpret_cast<Word*>(mem.data() + command), reinterpret_cast<Word*>(mem.data() + manager), nullptr);
    __asm { fnsave after }
    Word final_csr;
    __asm { stmxcsr final_csr }
    __asm { fxrstor saved }
    context = nullptr;
    out.header[0] = after.cw & 0xffff;
    out.header[1] = after.sw & 0xffff;
    out.header[2] = after.tw & 0xffff;
    out.header[3] = final_csr;
    out.registers = after.registers;
    std::memcpy(out.scratch.data(), scratch, 64);
    const Word final_desc = read(mem, command + 0x18);
    if (final_desc < base || final_desc - base > arena - 0xc8) return false;
    write(mem, command + 0x18, final_desc - base);
    const Word final_divisor_desc = read(mem, command + 0xfc);
    if (final_divisor_desc < base || final_divisor_desc - base > arena - 0xcc) return false;
    write(mem, command + 0xfc, final_divisor_desc - base);
    if (read(mem, manager + 0x78) != base + rows) return false;
    write(mem, manager + 0x10, read(in.memory, manager + 0x10));
    write(mem, manager + 0x78, read(in.memory, manager + 0x78));
    out.memory = mem;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (!load_gog_animesh_image(argv[1])) return 2;
    const auto* effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!effect || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    Input in{};
    Output out{};
    for (;;) {
        const size_t n = std::fread(&in, 1, sizeof(in), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(in) || !run(effect, in, out) || std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 4;
    }
    return std::fflush(stdout) == 0 ? 0 : 5;
}
