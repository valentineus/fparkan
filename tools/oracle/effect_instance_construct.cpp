// MSVC x86 /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG AniMesh.dll and --vectors. Binary packets use stdin and stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
using Instance = std::array<Word, 0x14c / 4 + 4>;
constexpr Word instance_offset = 8;
constexpr Word manager_address = 0x00300000;
constexpr Word image_address = 0x10000000;

struct Input {
    Word mode, scene_kind, start, serial, cw, sw, tw, mxcsr;
    Registers registers;
    Instance instance;
};
struct Output {
    Word result, calls, cw, sw, tw, mxcsr;
    Registers registers;
    Instance instance;
};
struct X87Image {
    Word cw, sw, tw, pointers[4];
    Registers registers;
};
static_assert(sizeof(Input) == 460 && sizeof(Output) == 452 && sizeof(X87Image) == 108);

using SceneKind = Word (__thiscall*)(const Word*);
static SceneKind read_scene_kind;
struct ObservedScene {
    const Word* table;
    const Word* scene;
    const Word* instance;
    const Word* input_instance;
    Word manager;
    Word calls;
    bool ordered;
};

// This table is used only for the controlled ordering cases. The getter still
// obtains the value from a separate AniMesh scene with its recorded class word.
static Word __fastcall observe_kind(ObservedScene* self, void*) {
    ++self->calls;
    self->ordered = self->instance[2] == self->manager;
    for (unsigned i = 0; i < 0x14c / 4; ++i) {
        if (i != 2 && self->instance[i] != self->input_instance[i]) self->ordered = false;
    }
    return read_scene_kind(self->scene);
}

static bool run(const BYTE* effect, const Word* scene_table, const Input& in, Output& out) {
    const Word top = (in.sw >> 11) & 7;
    if (in.mode > 1 || (in.cw != 0x007f && in.cw != 0x037f) ||
        in.sw > 0xffff || in.tw > 0xffff || (in.mxcsr & ~0x3fu) != 0x1f80 ||
        ((in.tw >> (((top - 1) & 7) * 2)) & 3) != 3) return false;

    Instance memory = in.instance;
    Word* const instance = memory.data() + instance_offset / 4;
    std::array<Word, 0x800 / 4> scene{};
    scene[0] = reinterpret_cast<Word>(scene_table);
    scene[0x6d8 / 4] = in.scene_kind;
    std::array<Word, 0xb8 / 4> manager{};
    std::array<Word, 12> observe_table{};
    observe_table[0x2c / 4] = reinterpret_cast<Word>(&observe_kind);
    ObservedScene observed{observe_table.data(), scene.data(), instance,
                           in.instance.data() + instance_offset / 4,
                           reinterpret_cast<Word>(manager.data()), 0, false};
    manager[0x0c / 4] = in.mode ? reinterpret_cast<Word>(&observed)
                                : reinterpret_cast<Word>(scene.data());
    const auto original_manager = manager;
    const auto original_scene = scene;

    using Construct = Word (__thiscall*)(Word*, Word, Word, Word*);
    const auto construct = reinterpret_cast<Construct>(effect + 0x7470);
    X87Image initial{in.cw, in.sw, in.tw, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    const Word mxcsr = in.mxcsr;
    __asm { fxsave saved }
    __asm { frstor initial }
    __asm { ldmxcsr mxcsr }
    const Word result = construct(instance, in.start, in.serial, manager.data());
    __asm { fnsave after }
    Word current_mxcsr;
    __asm { stmxcsr current_mxcsr }
    __asm { fxrstor saved }

    if (result != reinterpret_cast<Word>(instance) ||
        instance[0x08 / 4] != reinterpret_cast<Word>(manager.data()) ||
        instance[0x00 / 4] != reinterpret_cast<Word>(effect + 0x1e6f8) ||
        instance[0x90 / 4] != reinterpret_cast<Word>(effect + 0x1e6fc) ||
        manager != original_manager || scene != original_scene ||
        (in.mode && (observed.calls != 1 || !observed.ordered))) return false;
    instance[0x08 / 4] = manager_address;
    instance[0x00 / 4] = image_address + 0x1e6f8;
    instance[0x90 / 4] = image_address + 0x1e6fc;
    out = {instance_offset, observed.calls, after.cw & 0xffff, after.sw & 0xffff,
           after.tw & 0xffff, current_mxcsr, after.registers, memory};
    return true;
}

int wmain(int count, wchar_t** arguments) {
    if (count != 3 || std::wcscmp(arguments[2], L"--vectors")) return 2;
    const auto* animesh = reinterpret_cast<const BYTE*>(load_gog_animesh_image(arguments[1]));
    const auto* effect = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Effect.dll"));
    if (!animesh || !effect) return 3;
    const auto* scene_table = reinterpret_cast<const Word*>(animesh + 0x201d4);
    read_scene_kind = reinterpret_cast<SceneKind>(scene_table[0x2c / 4]);
    if (reinterpret_cast<const BYTE*>(read_scene_kind) != animesh + 0x2fd0) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 5;

    Input in{};
    Output out{};
    std::size_t bytes;
    while ((bytes = std::fread(&in, 1, sizeof(in), stdin)) != 0) {
        if (bytes != sizeof(in) || !run(effect, scene_table, in, out) ||
            std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 6;
    }
    return std::ferror(stdin) ? 7 : 0;
}
