// MSVC x86, /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG Effect.dll and --vectors. Synthetic interface bindings live in
// the fixture; the engine images are loaded normally without code patches.
#include "gog_camera.h"
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word arena_size = 0x1300;
constexpr Word instance[] = {0x100, 0x260};
constexpr Word absent = 0xffffffff;
constexpr Word mesh = 0x400, scene = 0x600, mesh_table = 0xe00, scene_table = 0xe40;
constexpr Word nodes = 0xf00;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Memory = std::array<BYTE, arena_size>;
struct Input {
    Word kind, count, id, order, anchors[2], selector, input, source, action;
    Word sw, tw, mxcsr, cell;
    Registers registers;
    Memory memory;
};
struct Output {
    Word result, cw, sw, tw, mxcsr, cell, calls, kind, receiver, node, selector, source, method;
    Registers registers;
    Memory memory;
};
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(Input) == 5000 && sizeof(Output) == 4996 && sizeof(X87Image) == 108);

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
    Word cell, calls, kind, receiver, node, selector, source;
};
static Context* context;
using NativeNode = Word (__stdcall*)(Word*, Word, Word, const Word**);
using NativeScene = Word (__stdcall*)(Word*, Word, const Word**);
static NativeNode native_node;
static NativeScene native_scene;

static void observe(Word kind, Word* receiver, Word node, Word selector) {
    auto& c = *context;
    ++c.calls;
    c.kind = kind;
    c.receiver = static_cast<Word>(reinterpret_cast<BYTE*>(receiver) - c.memory->data());
    c.node = node;
    c.selector = selector;
    const Word action = c.input->action;
    if (action & 1) c.cell ^= 0x91a2b3c4;
    if (action & 2) {
        Word csr;
        __asm { stmxcsr csr }
        csr |= 0x20;
        __asm { ldmxcsr csr }
    }
    if (action & 4) {
        const Word one = 0x3f800000;
        Word scratch;
        __asm { fld one }
        __asm { fstp scratch }
    }
    if (action & 8) {
        const Word at = c.input->input + 12;
        write(*c.memory, at, read(*c.memory, at) ^ 0x80000000);
    }
}

// These are methods of the fixture's synthetic receivers. Native modes
// forward the original arguments to the genuine AniMesh getter.
static Word __stdcall query_node(Word* self, Word node, Word selector, const Word** out) {
    observe(1, self, node, selector);
    Word result = 0x55aa55aa;
    if (context->input->kind == 3) result = native_node(self, node, selector, out);
    else *out = reinterpret_cast<const Word*>(context->memory->data() + context->input->source);
    context->source = static_cast<Word>(reinterpret_cast<const BYTE*>(*out) - context->memory->data());
    return result;
}
static Word __stdcall query_scene(Word* self, Word selector, const Word** out) {
    observe(2, self, absent, selector);
    Word result = 0x55aa55aa;
    if (context->input->kind == 4) result = native_scene(self, selector, out);
    else *out = reinterpret_cast<const Word*>(context->memory->data() + context->input->source);
    context->source = static_cast<Word>(reinterpret_cast<const BYTE*>(*out) - context->memory->data());
    return result;
}

static bool run(const BYTE* effect, const Input& in, Output& out) {
    if (in.kind > 4 || in.count > 2 || in.order > 3 || in.sw > 0xffff || in.tw > 0xffff ||
        (in.mxcsr & ~0x3f) != 0x1f80 || in.source > arena_size - 64 ||
        (in.input != absent && in.input > arena_size - 64) ||
        ((in.action & 8) && in.input == absent)) return false;
    alignas(16) Memory memory = in.memory;
    const Word base = reinterpret_cast<Word>(memory.data());
    // Rebase only the fixture's pointer fields. Check them on return, then
    // restore their original bytes for a bytewise arena comparison.
    struct Ref { Word at, value; };
    const std::array<Ref, 11> refs{{
        {0x0c, base + scene}, {0x1c, (in.kind == 1 || in.kind == 3) ? base + mesh : 0},
        {0x48, base + 0xc0}, {0x58, base + 0xd0},
        {0xc0, base + instance[in.order & 1]}, {0xc4, base + instance[(in.order >> 1) & 1]},
        {mesh, base + mesh_table}, {mesh + 0x1a8, base + nodes},
        {scene, base + scene_table}, {mesh_table + 0x10, reinterpret_cast<Word>(&query_node)},
        {scene_table + 0x20, reinterpret_cast<Word>(&query_scene)},
    }};
    for (const auto& ref : refs) write(memory, ref.at, ref.value);
    write(memory, 0x4c, in.count);
    write(memory, 0xd0, in.anchors[0]);
    write(memory, 0xd4, in.anchors[1]);
    write(memory, mesh + 0x1ac, 2);
    Context c{&in, &memory, in.cell, 0, 0, 0, absent, 0, absent};
    context = &c;
    X87Image initial{0x007f, in.sw, in.tw, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word csr = in.mxcsr;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr csr }
    using Set = Word (__stdcall*)(Word*, Word, Word, const Word*);
    const Word result = reinterpret_cast<Set>(effect + 0x4930)(
        reinterpret_cast<Word*>(memory.data()), in.id, in.selector,
        in.input == absent ? nullptr : reinterpret_cast<const Word*>(memory.data() + in.input));
    __asm { fnsave after }
    Word final_csr;
    __asm { stmxcsr final_csr }
    __asm { fxrstor saved }
    context = nullptr;
    for (const auto& ref : refs) {
        if (read(memory, ref.at) != ref.value) return false;
        write(memory, ref.at, read(in.memory, ref.at));
    }
    if (read(memory, 0x4c) != in.count || read(memory, 0xd0) != in.anchors[0] ||
        read(memory, 0xd4) != in.anchors[1] || read(memory, mesh + 0x1ac) != 2) return false;
    for (Word at : {0x4cu, 0xd0u, 0xd4u, mesh + 0x1ac}) write(memory, at, read(in.memory, at));
    Word normalized = absent;
    if (result != absent) {
        if (result < base || result - base >= arena_size) return false;
        normalized = result - base;
    }
    out = {normalized, after.cw & 0xffff, after.sw & 0xffff, after.tw & 0xffff,
           final_csr, c.cell, c.calls, c.kind, c.receiver, c.node, c.selector, c.source,
           c.kind ? (c.kind == 1 ? 0xe10u : 0xe60u) : 0u, after.registers, memory};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--vectors")) return 2;
    const std::filesystem::path effect_path(argv[1]);
    const auto camera_path = effect_path.parent_path() / L"Control.dll";
    if (!load_gog_camera_image(camera_path.c_str(), GogCameraImage::control)) return 3;
    const auto ani_path = effect_path.parent_path() / L"AniMesh.dll";
    const auto ani = reinterpret_cast<const BYTE*>(load_gog_animesh_image(ani_path.c_str()));
    const auto effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!ani || !effect || _wcsicmp(effect_path.filename().c_str(), L"Effect.dll")) return 4;
    native_node = reinterpret_cast<NativeNode>(ani + 0x5320);
    native_scene = reinterpret_cast<NativeScene>(ani + 0x2470);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        Input in;
        const auto size = std::fread(&in, 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output out{};
        if (size != sizeof(in) || !run(effect, in, out) ||
            std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 6;
    }
}
