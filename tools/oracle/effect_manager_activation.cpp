// MSVC x86, /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG AniMesh.dll and --vectors or --describe. No engine code is patched.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word absent = 0xffffffff, image = 0x10000000, manager_va = 0x200008;
constexpr Word scene_va[] = {0, 0x400000, 0x401000};
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Storage = std::array<Word, 50>;
using Trace = std::array<Word, 6>;
struct Input {
    Word op, owner, switch_at, switch_owner, writes, successes, iid, ticks;
    Word cw, sw, tw, mxcsr, action, cell;
    Registers registers;
    Storage storage;
};
struct Output {
    Word result, calls, cw, sw, tw, mxcsr, cell;
    std::array<Trace, 8> trace;
    Registers registers;
    Storage storage;
};
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(Input) == 336 && sizeof(Output) == 500 && sizeof(X87Image) == 108);

struct Scene { const Word* table; Word id; };
struct Context {
    const Input* in;
    Word* manager;
    Scene* scenes;
    Word calls, cell;
    std::array<Trace, 8> trace;
};
static Context* context;

static Word __fastcall scene_query(Scene* self, Word iid, Word* out) {
    auto& c = *context;
    if (c.calls >= c.trace.size()) return 0;
    const Word n = c.calls++;
    auto& t = c.trace[n];
    t[0] = self->id;
    t[1] = iid;
    t[2] = static_cast<Word>(reinterpret_cast<BYTE*>(out) - reinterpret_cast<BYTE*>(c.manager));
    t[3] = *out;
    if (c.in->action & 1) c.cell ^= 0x91a2b3c4;
    if (c.in->action & 2) {
        Word csr;
        __asm { stmxcsr csr }
        csr |= 0x20;
        __asm { ldmxcsr csr }
    }
    if (c.in->action & 4) {
        const Word one = 0x3f800000;
        Word scratch;
        __asm { fld one }
        __asm { fstp scratch }
    }
    if (c.in->action & 8) c.manager[0x38 / 4] ^= 0x80000000;
    if (c.in->writes & (1u << n)) *out = 0x70000000 | (self->id << 16) | iid;
    t[4] = *out;
    t[5] = (c.in->successes >> n) & 1;
    if (n == c.in->switch_at) {
        c.manager[2] = c.in->switch_owner ? reinterpret_cast<Word>(&c.scenes[c.in->switch_owner - 1]) : 0;
    }
    return t[5];
}

static bool smoke_create(const BYTE* effect) {
    const auto create = reinterpret_cast<Word (__stdcall*)(Word, Word, Word)>(
        GetProcAddress(reinterpret_cast<HMODULE>(const_cast<BYTE*>(effect)), "CreateFxManager"));
    if (!create) return false;
    const Word outer = create(0, 0, 0);
    if (!outer) return false;
    const auto table = *reinterpret_cast<const Word* const*>(outer);
    const auto release = reinterpret_cast<void (__thiscall*)(void*)>(table[1]);
    release(reinterpret_cast<void*>(outer));
    return true;
}

static bool run(const BYTE* effect, const Input& in, Output& out) {
    if (in.op > 2 || (in.op == 0 && !in.ticks) || in.owner > 2 || in.switch_owner > 2 || in.cw != 0x7f ||
        in.sw > 0xffff || in.tw > 0xffff || (in.mxcsr & ~0x3f) != 0x1f80 ||
        ((in.tw >> (((in.sw >> 11) - 1 & 7) * 2)) & 3) != 3) return false;
    Storage storage = in.storage;
    Word* const manager = storage.data() + 2;
    std::array<Word, 1> table{reinterpret_cast<Word>(&scene_query)};
    Scene scenes[] = {{table.data(), 1}, {table.data(), 2}};
    using Construct = Word* (__thiscall*)(Word*, Word*);
    const Word owner = in.owner ? reinterpret_cast<Word>(&scenes[in.owner - 1]) : 0;
    if (reinterpret_cast<Construct>(effect + 0x3ae0)(manager, reinterpret_cast<Word*>(owner)) != manager)
        return false;
    // Supply the caller's prior values in every output field.
    for (Word at = 0x0c; at <= 0x38; at += 4) manager[at / 4] = in.storage[2 + at / 4];
    manager[0x50 / 4] = in.storage[2 + 0x50 / 4];
    Context c{&in, manager, scenes, 0, in.cell, {}};
    context = &c;
    X87Image initial{in.cw, in.sw, in.tw, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word csr = in.mxcsr;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr csr }
    Word result;
    if (in.op == 0) {
        using Activate = Word (__fastcall*)(Word*, Word, Word);
        result = reinterpret_cast<Activate>(effect + 0x3d30)(manager, 4, in.ticks);
    } else {
        using Query = Word (__fastcall*)(Word*, Word, Word*);
        result = reinterpret_cast<Query>(effect + (in.op == 1 ? 0x3cf0 : 0x3ca0))(
            manager + (in.op == 1 ? 0 : 1), in.iid, manager + 0x50 / 4);
    }
    __asm { fnsave after }
    Word final_csr;
    __asm { stmxcsr final_csr }
    __asm { fxrstor saved }
    context = nullptr;
    const Word base = reinterpret_cast<Word>(effect);
    for (Word at : {0u, 4u, 0x44u, 0x54u, 0x64u, 0x74u, 0x84u}) {
        Word& value = manager[at / 4];
        if (value < base || value >= base + 0x30000) return false;
        value = image + (value - base);
    }
    Word& normalized_owner = manager[2];
    if (normalized_owner == reinterpret_cast<Word>(&scenes[0])) normalized_owner = scene_va[1];
    else if (normalized_owner == reinterpret_cast<Word>(&scenes[1])) normalized_owner = scene_va[2];
    else if (normalized_owner) return false;
    if (manager[0x50 / 4] == reinterpret_cast<Word>(manager)) manager[0x50 / 4] = manager_va;
    out = {result, c.calls, after.cw & 0xffff, after.sw & 0xffff, after.tw & 0xffff,
           final_csr, c.cell, c.trace, after.registers, storage};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto ani = reinterpret_cast<const BYTE*>(load_gog_animesh_image(argv[1]));
    const auto effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!ani || !effect || !smoke_create(effect)) return 3;
    if (!std::wcscmp(argv[2], L"--describe")) {
        std::printf("create/release ok\n");
        return 0;
    }
    if (std::wcscmp(argv[2], L"--vectors")) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input in;
        const auto size = std::fread(&in, 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output out{};
        if (size != sizeof(in) || !run(effect, in, out) ||
            std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
}
