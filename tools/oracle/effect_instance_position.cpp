// MSVC x86 /std:c++17 /EHsc /W4 /WX /MT /arch:IA32. Run with the GOG
// AniMesh.dll and --stdio. All pointers are rebased inside a bounded arena.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word arena_size = 0x900, absent = 0xffffffff;
constexpr Word inst0 = 0x100, inst1 = 0x280, mesh = 0x400, scene = 0x500;
constexpr Word mesh_table = 0x600, scene_table = 0x640;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Memory = std::array<BYTE, arena_size>;
struct Input {
    Word count, id, use_mesh, anchors[2], selector, position, source, action, sw, tw, mxcsr;
    Registers registers;
    Memory memory;
};
struct Output {
    Word result, cw, sw, tw, mxcsr, calls, kind, receiver, node, selector, initial, source;
    Registers registers;
    Memory memory;
};
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(Input) == 2432 && sizeof(Output) == 2432 && sizeof(X87Image) == 108);

static Word read(const Memory& memory, Word at) {
    Word value;
    std::memcpy(&value, memory.data() + at, sizeof(value));
    return value;
}
static void write(Memory& memory, Word at, Word value) {
    std::memcpy(memory.data() + at, &value, sizeof(value));
}

struct Context {
    const Input* input;
    Memory* memory;
    Word calls{}, kind{}, receiver{}, node{absent}, selector{}, initial{}, source{absent};
};
static Context* context;

static void observe(Word kind, Word* receiver, Word node, Word selector, const Word** out) {
    auto& c = *context;
    ++c.calls;
    c.kind = kind;
    c.receiver = static_cast<Word>(reinterpret_cast<BYTE*>(receiver) - c.memory->data());
    c.node = node;
    c.selector = selector;
    c.initial = reinterpret_cast<Word>(*out);
    if (c.input->action & 1) {
        const Word at = c.input->position;
        write(*c.memory, at, read(*c.memory, at) ^ 0x80000000);
    }
    if (c.input->action & 2) {
        const Word at = c.input->source + 12;
        write(*c.memory, at, read(*c.memory, at) ^ 0x80000000);
    }
    if (c.input->action & 4) {
        const Word one = 0x3f800000;
        Word scratch;
        __asm { fld one }
        __asm { fstp scratch }
    }
    if (c.input->action & 8) {
        Word csr;
        __asm { stmxcsr csr }
        csr |= 0x20;
        __asm { ldmxcsr csr }
    }
    *out = reinterpret_cast<const Word*>(c.memory->data() + c.input->source);
    c.source = c.input->source;
}
static Word __stdcall query_node(Word* self, Word node, Word selector, const Word** out) {
    observe(1, self, node, selector, out);
    return 0x55aa55aa;
}
static Word __stdcall query_scene(Word* self, Word selector, const Word** out) {
    observe(2, self, absent, selector, out);
    return 0x55aa55aa;
}

static bool run(const BYTE* effect, const Input& in, Output& out) {
    if (in.count > 2 || in.use_mesh > 1 || in.action > 15 || in.sw > 0xffff || in.tw > 0xffff ||
        ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80) || in.source > arena_size - 64 ||
        (in.position != absent && in.position > arena_size - 12) ||
        ((in.action & 1) && in.position == absent)) return false;
    const auto* fast = *reinterpret_cast<void* const* const*>(effect + 0x1e0bc);
    const auto* point = reinterpret_cast<const BYTE*>(fast[0x84 / 4]);
    const auto* ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi || point != ngi + 0x1cef0) return false;
    alignas(16) Memory memory = in.memory;
    const Word base = reinterpret_cast<Word>(memory.data());
    struct Ref { Word at, value; };
    const std::array<Ref, 10> refs{{
        {0x0c, base + scene}, {0x1c, in.use_mesh ? base + mesh : 0},
        {0x48, base + 0x80}, {0x58, base + 0x88}, {0x80, base + inst0},
        {0x84, base + inst1}, {mesh, base + mesh_table}, {scene, base + scene_table},
        {mesh_table + 0x10, reinterpret_cast<Word>(&query_node)},
        {scene_table + 0x20, reinterpret_cast<Word>(&query_scene)},
    }};
    for (const auto& ref : refs) write(memory, ref.at, ref.value);
    write(memory, 0x4c, in.count);
    write(memory, 0x88, in.anchors[0]);
    write(memory, 0x8c, in.anchors[1]);
    Context c{&in, &memory};
    context = &c;
    X87Image initial{0x007f, in.sw, in.tw, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word csr = in.mxcsr;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr csr }
    using Set = Word (__stdcall*)(Word*, Word, Word, const Word*);
    const Word result = reinterpret_cast<Set>(const_cast<BYTE*>(effect) + 0x4830)(
        reinterpret_cast<Word*>(memory.data()), in.id, in.selector,
        in.position == absent ? nullptr : reinterpret_cast<const Word*>(memory.data() + in.position));
    __asm { fnsave after }
    Word final_csr;
    __asm { stmxcsr final_csr }
    __asm { fxrstor saved }
    context = nullptr;
    for (const auto& ref : refs) {
        if (read(memory, ref.at) != ref.value) return false;
        write(memory, ref.at, read(in.memory, ref.at));
    }
    for (const Word at : {0x4cu, 0x88u, 0x8cu}) write(memory, at, read(in.memory, at));
    Word normalized = absent;
    if (result != absent) {
        if (result < base || result - base >= arena_size) return false;
        normalized = result - base;
    }
    out = {normalized, after.cw & 0xffff, after.sw & 0xffff, after.tw & 0xffff, final_csr,
           c.calls, c.kind, c.receiver, c.node, c.selector, c.initial, c.source, after.registers, memory};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 2;
    if (!load_gog_animesh_image(argv[1])) return 3;
    const auto* effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!effect || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    Input input{};
    Output output{};
    for (;;) {
        const size_t size = std::fread(&input, 1, sizeof(input), stdin);
        if (size == 0 && std::feof(stdin)) break;
        if (size != sizeof(input) || !run(effect, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    return std::fflush(stdout) == 0 ? 0 : 6;
}
