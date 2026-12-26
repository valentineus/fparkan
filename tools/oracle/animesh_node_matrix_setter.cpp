// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked AniMesh.dll. Binary requests and snapshots use stdin/stdout.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Matrix = std::array<Word, 16>;
using RawNode = std::array<Word, 0x130 / 4>;
using Mesh = std::array<Word, 0x200 / 4>;
constexpr unsigned radius_field = 0x150 / 4, root_field = 0x164 / 4;
constexpr unsigned base_field = 0x1a8 / 4, dirty_field = 0x1fc / 4;
constexpr unsigned world_field = 0x20 / 4, model_field = 0x60 / 4, cache_field = 0x110 / 4;

struct Node {
    Matrix world, model, local;
    Word cache;
};
struct Input {
    Word ordinal, mode, source_kind, source_node, source_start, flags, radius, post_radius, dirty;
    Matrix root_world, external;
    std::array<Word, 3> post_translation, post_center;
    Word pre_source_word;
    std::array<Node, 4> nodes;
};
struct Observation {
    Word mode, backing, radius, dirty, cache;
    Matrix world, model;
};
struct Output {
    Word backing, radius, dirty, control, status, tags, mxcsr;
    std::array<Observation, 2> observations;
    Matrix root_world;
    std::array<Node, 4> nodes;
    std::array<BYTE, 80> registers;
};
static_assert(sizeof(Input) == 976 && sizeof(Output) == 1252);

struct FloatState {
    Word control = 0x007f, status = 0, tags = 0xffff, pointers[4]{};
    BYTE st[80]{};
    Word mxcsr = 0x1f80;
};
static_assert(offsetof(FloatState, mxcsr) == 108);

struct Fixture;
struct Listener { const Word* table; Fixture* fixture; Word ordinal; };
struct Queue { const Word* table; std::array<Listener*, 2> entries; };
struct Fixture {
    const Input& input;
    Output& output;
    Mesh mesh{};
    std::array<RawNode, 4> nodes{};
    std::array<Word, 7> queue_table{};
    std::array<Word, 21> listener_table{};
    Listener decoy{listener_table.data(), this, 1 - input.ordinal};
    Listener target{listener_table.data(), this, input.ordinal};
    Queue queue{queue_table.data(), {&decoy, &target}};
    Word* aliased_source = nullptr;
    Word backing = 0;
    unsigned notifications = 0;

    RawNode& target_row() { return nodes[2 * backing + input.ordinal]; }
};

static Word __stdcall all_listeners(Queue* queue, Listener*** out) {
    *out = queue->entries.data();
    return static_cast<Word>(queue->entries.size());
}

static Word __stdcall listener_ordinal(Listener* listener) { return listener->ordinal; }

static void replace_translation(Word* matrix, const std::array<Word, 3>& position) {
    for (unsigned lane = 0; lane < 3; ++lane) matrix[4 * lane + 3] = position[lane];
}

static void __stdcall notify(Listener* self, Listener* repeated, Word mode) {
    auto& fixture = *self->fixture;
    if (self != repeated || self != &fixture.target || fixture.notifications >= 2 ||
        mode != 4 + fixture.notifications) std::abort();
    auto& row = fixture.target_row();
    auto& mesh = fixture.mesh;
    auto& event = fixture.output.observations[fixture.notifications++];
    event.mode = mode;
    event.backing = fixture.backing;
    event.radius = mesh[radius_field];
    event.dirty = mesh[dirty_field];
    event.cache = row[cache_field];
    std::copy_n(row.begin() + world_field, 16, event.world.begin());
    std::copy_n(row.begin() + model_field, 16, event.model.begin());
    const auto& input = fixture.input;
    if (mode == 4) {
        if (input.flags & 1) {
            fixture.backing = 1;
            mesh[base_field] = reinterpret_cast<Word>(&fixture.nodes[2]);
        }
        if (input.flags & 2) *fixture.aliased_source = input.pre_source_word;
    } else {
        if (input.flags & 4)
            replace_translation(row.data() + world_field, input.post_translation);
        if (input.flags & 8) {
            replace_translation(mesh.data() + root_field, input.post_center);
            mesh[radius_field] = input.post_radius;
        }
    }
}

static void call_setter(const BYTE* entry, Word* mesh, Word ordinal, Word mode, const Word* matrix,
                        FloatState* fp) {
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        push matrix
        push mode
        push ordinal
        push mesh
        call entry
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
}

static bool run(const BYTE* entry, const Input& input, Output& output) {
    if (input.ordinal > 1 || input.source_kind > 1 || input.source_node > 1 ||
        input.source_start > 32 || input.flags > 15 ||
        (input.source_kind ? (input.flags & 1) : (input.flags & 2))) return false;

    Fixture fixture{input, output};
    auto& mesh = fixture.mesh;
    for (Word i = 0; i < mesh.size(); ++i) mesh[i] = 0x53b00000 + i;
    fixture.queue_table[0x18 / 4] = reinterpret_cast<Word>(&all_listeners);
    fixture.listener_table[0x40 / 4] = reinterpret_cast<Word>(&listener_ordinal);
    fixture.listener_table[0x50 / 4] = reinterpret_cast<Word>(&notify);
    mesh[0x1c / 4] = reinterpret_cast<Word>(&fixture.queue);
    mesh[base_field] = reinterpret_cast<Word>(fixture.nodes.data());
    mesh[0x1ac / 4] = 2;
    mesh[radius_field] = input.radius;
    mesh[dirty_field] = input.dirty;
    std::copy(input.root_world.begin(), input.root_world.end(), mesh.begin() + root_field);
    constexpr unsigned local_field = 0xa0 / 4;
    for (Word i = 0; i < fixture.nodes.size(); ++i) {
        auto& row = fixture.nodes[i];
        const auto& node = input.nodes[i];
        for (Word w = 0; w < row.size(); ++w) row[w] = 0x53b10000 + 256 * i + w;
        std::copy(node.world.begin(), node.world.end(), row.begin() + world_field);
        std::copy(node.model.begin(), node.model.end(), row.begin() + model_field);
        std::copy(node.local.begin(), node.local.end(), row.begin() + local_field);
        row[cache_field] = node.cache;
    }
    const auto original_mesh = mesh;
    const auto original_nodes = fixture.nodes;
    if (input.source_kind)
        fixture.aliased_source = fixture.nodes[input.source_node].data() + world_field + input.source_start;
    const Word* source = input.source_kind ? fixture.aliased_source : input.external.data();

    FloatState fp{};
    call_setter(entry, mesh.data(), input.ordinal, input.mode, source, &fp);
    output.backing = fixture.backing;
    output.radius = mesh[radius_field];
    output.dirty = mesh[dirty_field];
    output.control = fp.control & 0xffff;
    output.status = fp.status & 0xffff;
    output.tags = fp.tags & 0xffff;
    output.mxcsr = fp.mxcsr;
    std::copy_n(mesh.begin() + root_field, 16, output.root_world.begin());
    for (Word i = 0; i < fixture.nodes.size(); ++i) {
        const auto& row = fixture.nodes[i];
        auto& node = output.nodes[i];
        std::copy_n(row.begin() + world_field, 16, node.world.begin());
        std::copy_n(row.begin() + model_field, 16, node.model.begin());
        std::copy_n(row.begin() + local_field, 16, node.local.begin());
        node.cache = row[cache_field];
        for (Word w = 0; w < row.size(); ++w) {
            if ((w >= world_field && w < local_field + 16) || w == cache_field) continue;
            if (row[w] != original_nodes[i][w]) return false;
        }
    }
    const unsigned top = (output.status >> 11) & 7;
    for (unsigned i = 0; i < 8; ++i)
        std::copy_n(fp.st + 10 * i, 10, output.registers.begin() + 10 * ((i + top) & 7));
    for (Word i = 0; i < mesh.size(); ++i) {
        if (i == radius_field || i == base_field || i == dirty_field ||
            (i >= root_field && i < root_field + 16)) continue;
        if (mesh[i] != original_mesh[i]) return false;
    }
    return fixture.notifications == 2 &&
        mesh[base_field] == reinterpret_cast<Word>(&fixture.nodes[2 * fixture.backing]);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    const auto entry = reinterpret_cast<const BYTE*>(module) + 0x53b0;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(entry, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
