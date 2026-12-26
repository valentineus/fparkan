// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked AniMesh.dll. Binary packets use stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned max_rows = 8;
constexpr unsigned provider_stride = 0x2c / 4, model_stride = 0x130 / 4;
constexpr unsigned amount_field = 0x08 / 4, processed_field = 0x0c / 4, ratio_field = 0x14 / 4;
constexpr unsigned stage_field = 0x18 / 4, stage_count_field = 0x1c / 4, flags_field = 0x28 / 4;
constexpr unsigned model_stage_field = 0x1c / 4, model_ratio_field = 0x124 / 4;

struct InputRow { Word parent, amount, maximum, processed, ratio, stage, stage_count, flags; };
struct Input { Word count, root, effects, aggregate; std::array<InputRow, max_rows> rows; };
struct Event { Word kind, ordinal, value; };
struct OutputRow { Word amount, processed, ratio, stage, flags, model_stage, model_ratio; };
struct Output {
    Word aggregate, dirty, event_count;
    std::array<Event, 2 * max_rows> events;
    std::array<OutputRow, max_rows> rows;
};
static_assert(sizeof(Input) == 272 && sizeof(Output) == 428);

using NativeProperty = Word (__stdcall*)(Word*, Word, Word, Word);
using NativeStage = Word (__stdcall*)(Word*, Word, Word);
static NativeProperty native_ratio, native_flags;
static NativeStage native_stage;

struct Fixture {
    const Input& input;
    Output& output;
    bool lifecycle = false;

    void event(Word kind, Word ordinal, Word value) {
        if (ordinal >= input.count || output.event_count == output.events.size()) std::abort();
        output.events[output.event_count++] = {kind, ordinal, value};
    }
};
static Fixture* current;

static Word __fastcall query_maximum(Word*, Word ordinal, Word selector, Word* out) {
    if (selector != 3 || ordinal >= current->input.count) std::abort();
    *out = current->input.rows[ordinal].maximum;
    return 1;
}

static Word __stdcall publish_ratio(Word* mesh, Word ordinal, Word selector, Word ratio) {
    if (selector != 0x200) std::abort();
    current->event(1, ordinal, ratio);
    return native_ratio(mesh, ordinal, selector, ratio);
}

static Word __stdcall publish_stage(Word* mesh, Word ordinal, Word stage) {
    current->event(2, ordinal, stage);
    return native_stage(mesh, ordinal, stage);
}

static Word __stdcall publish_flags(Word* mesh, Word ordinal, Word mode, Word mask) {
    if (ordinal >= current->input.count || mode != 0x101 || mask != 4) std::abort();
    // The Rust callbacks compared here do not support the active lifecycle path.
    current->lifecycle = true;
    return native_flags(mesh, ordinal, mode, mask);
}

static Word cascade(const BYTE* entry, Word* owner, Word root, Word effects) {
    alignas(16) BYTE saved[512];
    const unsigned short control = 0x007f;
    unsigned short after;
    __asm {
        fxsave saved
        fninit
        fldcw control
        push effects
        push root
        mov ecx, owner
        call entry
        fnstcw after
        fxrstor saved
    }
    return after;
}

static bool run(const BYTE* entry, const Input& input, Output& result) {
    if (!input.count || input.count > max_rows || input.root >= input.count ||
        input.effects & 0xff || input.aggregate >= 0x7f800000) return false;
    std::array<Word, 0x600 / 4> owner{};
    std::array<Word, 0x200 / 4> mesh{};
    std::array<std::array<Word, provider_stride>, max_rows> provider{};
    std::array<std::array<Word, model_stride>, max_rows> model_nodes{};
    std::array<Word, 4> provider_vtable{};
    std::array<Word, 18> mesh_vtable{};
    std::array<Word, max_rows + 1> visible{};
    for (Word i = 0; i < input.count; ++i) {
        const auto& row = input.rows[i];
        if ((row.parent != 0xffffffff && row.parent >= i) || !row.maximum ||
            row.maximum >= 0x7f800000 || row.amount > row.maximum || row.processed > row.maximum ||
            row.ratio > 0x3f800000 || !row.stage_count || row.stage_count > 32 || row.stage > row.stage_count ||
            !(row.flags & 2) || row.flags & ~0x1deu ||
            ((row.flags & 0x0c) && row.parent >= i)) return false;
        auto& p = provider[i];
        p[1] = row.parent;
        p[amount_field] = row.amount;
        p[processed_field] = row.processed;
        p[ratio_field] = row.ratio;
        p[stage_field] = row.stage;
        p[stage_count_field] = row.stage_count;
        p[0x24 / 4] = 0xffffffff;
        p[flags_field] = row.flags;
        auto& node = model_nodes[i];
        node[model_stage_field] = row.stage < row.stage_count ? row.stage : row.stage_count - 1;
        node[model_ratio_field] = row.ratio;
        visible[i] = reinterpret_cast<Word>(node.data());
    }
    provider_vtable[0x0c / 4] = reinterpret_cast<Word>(&query_maximum);
    mesh_vtable[0x20 / 4] = reinterpret_cast<Word>(&publish_flags);
    mesh_vtable[0x34 / 4] = reinterpret_cast<Word>(&publish_ratio);
    mesh_vtable[0x44 / 4] = reinterpret_cast<Word>(&publish_stage);
    owner[0x04 / 4] = reinterpret_cast<Word>(provider_vtable.data());
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    owner[0x50 / 4] = 4;
    owner[0x55c / 4] = reinterpret_cast<Word>(provider.data());
    owner[0x560 / 4] = input.count;
    owner[0x590 / 4] = input.aggregate;
    mesh[0] = reinterpret_cast<Word>(mesh_vtable.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(model_nodes.data());
    mesh[0x1ac / 4] = input.count;
    mesh[0x1b8 / 4] = reinterpret_cast<Word>(visible.data());
    mesh[0x1bc / 4] = input.count;
    mesh[0x1c0 / 4] = max_rows + 1;
    auto expected_owner = owner;
    const auto expected_mesh = mesh;
    const auto expected_visible = visible;
    auto expected_provider = provider;
    auto expected_nodes = model_nodes;
    Fixture fixture{input, result};
    current = &fixture;
    const Word control = cascade(entry, owner.data(), input.root, input.effects);
    current = nullptr;
    if (fixture.lifecycle || control != 0x007f) return false;
    result.aggregate = owner[0x590 / 4];
    result.dirty = owner[0x598 / 4] & 0xff;
    expected_owner[0x590 / 4] = result.aggregate;
    expected_owner[0x598 / 4] = result.dirty;
    for (Word i = 0; i < input.count; ++i) {
        const auto& p = provider[i];
        const auto& node = model_nodes[i];
        result.rows[i] = {p[amount_field], p[processed_field], p[ratio_field], p[stage_field],
                          p[flags_field], node[model_stage_field], node[model_ratio_field]};
        for (Word field : {amount_field, processed_field, ratio_field, stage_field, flags_field})
            expected_provider[i][field] = p[field];
        expected_nodes[i][model_stage_field] = node[model_stage_field];
        expected_nodes[i][model_ratio_field] = node[model_ratio_field];
    }
    return owner == expected_owner && mesh == expected_mesh && visible == expected_visible &&
        provider == expected_provider && model_nodes == expected_nodes;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto ani = reinterpret_cast<const BYTE*>(load_gog_animesh_image(argv[1]));
    const auto control = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!ani || !control) return 3;
    native_flags = reinterpret_cast<NativeProperty>(ani + 0x5500);
    native_ratio = reinterpret_cast<NativeProperty>(ani + 0x5750);
    native_stage = reinterpret_cast<NativeStage>(ani + 0x5810);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(control + 0x11130, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
