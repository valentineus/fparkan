// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG AniMesh.dll and --stage-vectors or --effect-vectors.
// Binary packets use stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
struct Input { Word count, ratio, previous, error, sw, tw; Registers registers; };
struct Output { Word stage, visible_stage, error, sw, tw; Registers registers; };
static_assert(sizeof(Input) == 104 && sizeof(Output) == 100 && sizeof(X87Image) == 108);

static void invoke(const BYTE* entry, Word* owner, const X87Image* before,
                   X87Image* after, Word* mxcsr) {
    alignas(16) BYTE saved[512];
    const Word default_mxcsr = 0x1f80;
    __asm {
        fxsave saved
        mov eax, before
        frstor [eax]
        ldmxcsr default_mxcsr
        push 0
        push 0
        mov ecx, owner
        call entry
        mov eax, after
        fnsave [eax]
        mov eax, mxcsr
        stmxcsr [eax]
        fxrstor saved
    }
}

static bool run(BYTE* control, const BYTE* ani, const Input& input, Output& output) {
    // Keep all packet-derived addresses local. The numeric mode never uses an
    // effect descriptor or scene, and bit 2 disables 11920 on stage changes.
    if ((input.ratio & 0x7fffffff) > 0x3f800000 ||
        ((input.ratio & 0x80000000) && input.ratio != 0x80000000) ||
        input.sw > 0xffff || input.tw > 0xffff) return false;
    const unsigned top = (input.sw >> 11) & 7;
    for (unsigned gap : {1u, 2u})
        if (((input.tw >> (((top - gap) & 7) * 2)) & 3) != 3) return false;

    std::array<Word, 0x668 / 4> owner{};
    std::array<Word, 0x200 / 4> mesh{};
    std::array<Word, 18> vtable{};
    std::array<Word, 0x130 / 4> node;
    std::array<Word, 0x2c / 4> provider;
    node.fill(0x33333333);
    provider.fill(0xbadfaade);
    vtable[0x44 / 4] = reinterpret_cast<Word>(ani + 0x5810);
    mesh[0] = reinterpret_cast<Word>(vtable.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(node.data());
    mesh[0x1ac / 4] = 1;
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    owner[0x55c / 4] = reinterpret_cast<Word>(provider.data());
    owner[0x560 / 4] = 1;
    provider[0x08 / 4] = 0x42c80000;
    provider[0x14 / 4] = input.ratio;
    provider[0x18 / 4] = input.previous;
    provider[0x1c / 4] = input.count;
    provider[0x24 / 4] = 0xffffffff;
    provider[0x28 / 4] = 2;

    const auto previous_owner = owner;
    const auto previous_mesh = mesh;
    auto expected_node = node;
    auto expected_provider = provider;
    X87Image before{0x007f, input.sw, input.tw, {}, input.registers}, after{};
    auto& crt_errno = *reinterpret_cast<Word*>(control + 0x4957c);
    const Word saved_errno = crt_errno;
    crt_errno = input.error;
    Word mxcsr;
    invoke(control + 0x11220, owner.data(), &before, &after, &mxcsr);
    output = {provider[0x18 / 4], node[0x1c / 4], crt_errno,
              after.sw & 0xffff, after.tw & 0xffff, after.registers};
    crt_errno = saved_errno;

    expected_provider[0x0c / 4] = expected_provider[0x08 / 4];
    if (input.previous != output.stage) {
        expected_provider[0x28 / 4] |= 0x200;
        expected_provider[0x18 / 4] = output.stage;
        expected_node[0x1c / 4] = output.visible_stage;
    }
    return owner == previous_owner && mesh == previous_mesh && node == expected_node &&
        provider == expected_provider && (after.cw & 0xffff) == 0x007f && mxcsr == 0x1f80;
}

namespace effects {

using Pose = std::array<Word, 16>;
using Provider = std::array<Word, 0x2c / 4>;
using Node = std::array<Word, 0x130 / 4>;
using Record = std::array<Word, 0x48 / 4>;
using Descriptor = std::array<Word, 792 / 4>;
constexpr unsigned ordinal = 1, node_count = 2;
constexpr Word scene_id = 0x11223344, effect_id = 0x10000000, resource = 0x61a;
static Pose observed_pose;
static std::array<Word, 3> observed_strength;
static std::array<Word, 32> calls;
static unsigned events;
static bool want_target, skip_target;
static Word expected_target;
static constexpr Word center_scale = 0x3f400000;
struct Request {
    Word actor_class, target_mode, target_override, source, fallback, axis_mode, coefficient;
    Pose pose;
    Descriptor descriptor;
};
struct Reply {
    Word stage, mesh_stage, processed, flags, count, counter, error, sw, tw, mxcsr, event_count;
    Record record;
    Pose placement;
    std::array<Word, 3> scale;
    std::array<Word, 32> events;
    Registers registers;
};
static_assert(sizeof(Request) == 884 && sizeof(Reply) == 400);
static unsigned source_kind;
static bool fallback_open;
static const Descriptor* active_descriptor;
static Word source_record_token;
static constexpr Word positioned_id = 0x76543210;
static constexpr std::array<Word, 3> source_axis{0x3f400000, 0x40000000, 0xbf800000};
static constexpr std::array<Word, 3> positioned_axis{0x3f800000, 0x40400000, 0x40a00000};
static std::array<Word,12> anchor;

static void event(Word mark);

static Word* __fastcall source_state(Word*, Word) {
    static std::array<Word,3> state{};
    event(0x1145e);
    if (source_kind == 1) return nullptr;
    state[2] = source_kind == 2 ? 0 : reinterpret_cast<Word>(anchor.data());
    return state.data();
}

static Word* __fastcall resolve_source(Word*, const Word* input, Word mode) {
    if (input != anchor.data() || mode != 0x0a) std::abort();
    static std::array<Word,0x78/4> source{};
    source[0x08/4] = reinterpret_cast<Word>(positioned_axis.data());
    source[0x74/4] = source_record_token;
    event(0x114aa);
    return source.data();
}

static const Word* __stdcall source_variant(Word*, Word token) {
    if (token != source_record_token) std::abort();
    static Word variant = 3;
    event(0x114fd);
    return &variant;
}

static Word __fastcall query_source_variant(Word*, Word type, Word** out) {
    if (type != 0xd) std::abort();
    static std::array<Word, 10> vtable{};
    vtable[0x24/4] = reinterpret_cast<Word>(&source_variant);
    static Word self;
    self = reinterpret_cast<Word>(vtable.data());
    event(0x114ec);
    if (source_kind == 5) return 0;
    *out = &self;
    return 1;
}

static void event(Word mark) {
    if (events == calls.size()) std::abort();
    calls[events++] = mark;
}

static void __fastcall query_center(Word*, const Word* pair, Word selector, Word* out, const Word* options) {
    if (pair[0] != scene_id || pair[1] != ordinal || selector != 2 || !options) std::abort();
    event(0x1158a);
    out[0] = observed_pose[3]; out[1] = observed_pose[7]; out[2] = observed_pose[11]; out[3] = center_scale;
}

using NodeMatrix = Word (__stdcall*)(Word*, Word, Word, const Word**);
using SceneMatrix = Word (__stdcall*)(Word*, Word, const Word**);
using SceneList = Word (__stdcall*)(Word*, Word**);
using MeshStage = Word (__stdcall*)(Word*, Word, Word);
static NodeMatrix native_mesh_matrix;
static SceneMatrix native_scene_matrix;
static SceneList native_scene_list;
static MeshStage native_mesh_stage;

static Word __stdcall mesh_matrix(Word* mesh, Word node, Word mode, const Word** out) {
    if (node != ordinal || mode != 2) std::abort();
    event(0x115c3);
    return native_mesh_matrix(mesh, node, mode, out);
}

static Word __stdcall scene_matrix(Word* scene, Word mode, const Word** out) {
    if (mode != 2) std::abort();
    event(0x115d3);
    return native_scene_matrix(scene, mode, out);
}

static Word __stdcall scene_list(Word* scene, Word** list) {
    event(0x11af0000);
    return native_scene_list(scene, list);
}

static Word __stdcall mesh_stage(Word* mesh, Word node, Word stage) {
    if (node != ordinal) std::abort();
    event(0x58100000 | stage);
    return native_mesh_stage(mesh, node, stage);
}

struct Listener { Word* vtable; Word id; };
static Word __stdcall listener_ordinal(Listener* listener) {
    event(0x40000000 | listener->id);
    return listener->id != 0;
}
static Word __fastcall query_listener(Listener* listener, Word iid, Listener** out) {
    if (iid != 0x16) std::abort();
    event(0x16000000 | listener->id);
    if (listener->id == 1) return 0;
    *out = listener;
    return 1;
}
static void __stdcall release_listener(Listener* listener) {
    event(0x1c000000 | listener->id);
}

static Word __stdcall target_predicate(Word*) {
    event(0x1178d);
    return Word(skip_target);
}

static Word* __stdcall resolve_target(Word*, Word target) {
    if (target == positioned_id) {
        static Word vtable[1]{};
        static Word object;
        vtable[0] = reinterpret_cast<Word>(&query_source_variant);
        object = reinterpret_cast<Word>(vtable);
        event(0x114cf);
        return source_kind == 4 ? nullptr : &object;
    }
    if (target != expected_target) std::abort();
    event(0x11783);
    static std::array<Word, 22> methods{};
    methods[0x54 / 4] = reinterpret_cast<Word>(&target_predicate);
    static Word state;
    state = reinterpret_cast<Word>(methods.data());
    return want_target ? &state : nullptr;
}

static Word __stdcall open_effect(Word*, const char* archive, const char* name) {
    const auto* bytes = reinterpret_cast<const char*>(active_descriptor->data());
    const unsigned offset = static_cast<unsigned>(archive - bytes);
    if (offset != 0x18) {
        const unsigned expected = 0x58 + 0x40 * (source_kind == 3 ? 10 : 3);
        if (offset != expected || name != archive + 0x20) std::abort();
        event(0x117ed);
        return fallback_open ? 0xffffffff : resource;
    }
    if (name != archive + 0x20) std::abort();
    event(0x11805);
    return resource;
}

static Word __stdcall create_effect(Word*, Word id, const Word* pair, Word serial) {
    if (id != resource || pair[0] != scene_id || pair[1] != ordinal || serial != effect_id)
        std::abort();
    event(0x1184f);
    return 1;
}

static void __stdcall matrix_effect(Word*, Word serial, Word selector, const Pose* matrix) {
    if (serial != effect_id || selector != 2 || !matrix) std::abort();
    event(0x1186a);
    observed_pose = *matrix;
}

static void __stdcall strength_effect(Word*, Word serial, const std::array<Word,3>* value) {
    if (serial != effect_id || !value) std::abort();
    event(0x11897);
    observed_strength = *value;
}

static bool run(BYTE* control, const BYTE* ani, const Request& packet, Reply& reply) {
    if ((packet.actor_class != 4 && packet.actor_class != 9) ||
        packet.target_mode > 2 || packet.source > 6 || packet.fallback > 1 ||
        packet.descriptor[0] != 1) return false;
    if (native_mesh_matrix == nullptr) {
        native_mesh_matrix = reinterpret_cast<NodeMatrix>(ani + 0x5320);
        native_scene_matrix = reinterpret_cast<SceneMatrix>(ani + 0x2470);
        native_scene_list = reinterpret_cast<SceneList>(ani + 0x17760);
        native_mesh_stage = reinterpret_cast<MeshStage>(ani + 0x5810);
    }
    Descriptor descriptor = packet.descriptor;
    descriptor[5] = packet.axis_mode;
    descriptor[1] = packet.coefficient;
    const Pose& pose = packet.pose;
    const Word actor_class = packet.actor_class, target_mode = packet.target_mode;
    source_kind = packet.source;
    fallback_open = packet.fallback != 0;
    using Queue = std::array<Record, 2>;
    std::array<Word, 0x668 / 4> self{};
    std::array<Word, 0x800 / 4> scene{};
    std::array<Word, 0x200 / 4> mesh{};
    std::array<Provider, node_count> providers{};
    std::array<Node, node_count> nodes{};
    Queue rows;
    for (auto& row : rows) row.fill(0x98210010);
    std::array<Word, 18> scene_vtable{}, mesh_vtable{}, center_vtable{}, effect_vtable{}, target_vtable{};
    std::array<Word, 8> anchor_vtable{}, source_vtable{};
    scene_vtable[0x18 / 4] = reinterpret_cast<Word>(&scene_list);
    scene_vtable[0x20 / 4] = reinterpret_cast<Word>(&scene_matrix);
    scene_vtable[0x24 / 4] = reinterpret_cast<Word>(ani + 0x17d60);
    mesh_vtable[0x10 / 4] = reinterpret_cast<Word>(&mesh_matrix);
    mesh_vtable[0x44 / 4] = reinterpret_cast<Word>(&mesh_stage);
    center_vtable[0x0c / 4] = reinterpret_cast<Word>(&query_center);
    effect_vtable[0x10 / 4] = reinterpret_cast<Word>(&open_effect);
    effect_vtable[0x14 / 4] = reinterpret_cast<Word>(&create_effect);
    effect_vtable[0x20 / 4] = reinterpret_cast<Word>(&strength_effect);
    effect_vtable[0x28 / 4] = reinterpret_cast<Word>(&matrix_effect);
    target_vtable[0x2c / 4] = reinterpret_cast<Word>(&resolve_target);
    Word center = reinterpret_cast<Word>(center_vtable.data());
    Word effects = reinterpret_cast<Word>(effect_vtable.data());
    Word world = reinterpret_cast<Word>(target_vtable.data());
    anchor_vtable[0x1c / 4] = reinterpret_cast<Word>(&source_state);
    source_vtable[0x18 / 4] = reinterpret_cast<Word>(&resolve_source);
    Word anchor_obj = reinterpret_cast<Word>(anchor_vtable.data());
    Word source = reinterpret_cast<Word>(source_vtable.data());
    self[0x1c / 4] = reinterpret_cast<Word>(scene.data());
    self[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    self[0x28 / 4] = reinterpret_cast<Word>(&center);
    self[0x34 / 4] = source_kind != 0 ? reinterpret_cast<Word>(&anchor_obj) : 0;
    self[0x3c / 4] = reinterpret_cast<Word>(&effects);
    self[0x40 / 4] = reinterpret_cast<Word>(&world);
    self[0x44 / 4] = reinterpret_cast<Word>(&source);
    self[0x50 / 4] = actor_class;
    self[0x54c / 4] = packet.target_override;
    self[0x55c / 4] = reinterpret_cast<Word>(providers.data());
    self[0x560 / 4] = node_count;
    self[0x57c / 4] = reinterpret_cast<Word>(rows.data());
    self[0x584 / 4] = rows.size();
    self[0x5e4 / 4] = 0xffffffff;
    self[0x660 / 4] = 0x42800000;
    std::array<Word, 17> listener_vtable{};
    listener_vtable[0] = reinterpret_cast<Word>(&query_listener);
    listener_vtable[0x1c / 4] = reinterpret_cast<Word>(&release_listener);
    listener_vtable[0x40 / 4] = reinterpret_cast<Word>(&listener_ordinal);
    std::array<Listener, 4> listeners;
    std::array<Listener*, 4> links;
    for (Word id = 0; id < listeners.size(); ++id) {
        listeners[id] = {listener_vtable.data(), id};
        links[id] = &listeners[id];
    }
    scene[0] = reinterpret_cast<Word>(scene_vtable.data());
    scene[0x10 / 4] = reinterpret_cast<Word>(links.data());
    scene[0x14 / 4] = static_cast<Word>(links.size());
    scene[0x120 / 4] = scene_id;
    for (unsigned i = 0; i < 16; ++i) scene[0x778 / 4 + i] = i % 5 == 0 ? 0x3f800000 : 0;
    reinterpret_cast<BYTE*>(scene.data())[0x7ba] = 1;
    mesh[0] = reinterpret_cast<Word>(mesh_vtable.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(nodes.data());
    mesh[0x1ac / 4] = node_count;
    for (unsigned i = 0; i < pose.size(); ++i) nodes[ordinal][0x20 / 4 + i] = pose[i];
    nodes[ordinal][0x1c / 4] = 0x33333333;
    auto& p = providers[ordinal];
    p[0x08 / 4] = 0;
    p[0x0c / 4] = 0x44098000;
    p[0x1c / 4] = 1;
    p[0x28 / 4] = 2;
    auto* catalog = reinterpret_cast<Word*>(control + 0x42750);
    const Word old_count = catalog[2], old_table = catalog[9];
    Word entry = reinterpret_cast<Word>(descriptor.data());
    catalog[2] = 1;
    catalog[9] = reinterpret_cast<Word>(&entry);
    active_descriptor = &descriptor;
    anchor = {};
    anchor[0] = source_kind == 3 ? 0 : positioned_id;
    anchor[1] = 0x98765432;
    anchor[2] = 0x13572468;
    anchor[3] = 0x15600001;
    anchor[4] = 0x24681000;
    for (unsigned i = 0; i < source_axis.size(); ++i) anchor[0x24/4+i] = source_axis[i];
    source_record_token = 0xf0127acb;
    auto expected_self = self;
    const auto expected_scene = scene;
    const auto expected_mesh = mesh;
    auto expected_nodes = nodes;
    auto expected_providers = providers;
    const auto expected_tail = rows[1];
    observed_pose = pose;
    events = 0;
    want_target = target_mode != 0;
    skip_target = target_mode == 2;
    expected_target = packet.target_override ? packet.target_override : scene_id;
    calls.fill(0);
    observed_strength.fill(0);

    X87Image initial{0x007f, 0, 0xffff, {}, {}}, final_image{};
    alignas(16) BYTE saved[512];
    const Word default_mxcsr = 0x1f80;
    Word mxcsr;
    const auto* entrypoint = control + 0x11220;
    Word* const owner = self.data();
    auto& crt_errno = *reinterpret_cast<Word*>(control + 0x4957c);
    const Word saved_errno = crt_errno;
    crt_errno = 0x82351300;
    __asm {
        fxsave saved
        frstor initial
        ldmxcsr default_mxcsr
        push 1
        push ordinal
        mov ecx, owner
        call entrypoint
        fnsave final_image
        stmxcsr mxcsr
        fxrstor saved
    }
    catalog[2] = old_count;
    catalog[9] = old_table;
    reply = {p[6], nodes[ordinal][7], p[3], p[10], self[0x580 / 4], self[0x5e4 / 4],
             crt_errno, final_image.sw & 0xffff, final_image.tw & 0xffff, mxcsr, events,
             rows[0], observed_pose, observed_strength, calls, final_image.registers};
    crt_errno = saved_errno;

    expected_self[0x580 / 4] = 1;
    expected_self[0x5e4 / 4] = 0;
    expected_nodes[ordinal][7] = 0;
    expected_providers[ordinal][3] = 0;
    expected_providers[ordinal][6] = 1;
    expected_providers[ordinal][10] = 0x202;
    if (reply.record[0] != entry) return false;
    reply.record[0] = 0xc0ffee;
    return self == expected_self && scene == expected_scene && mesh == expected_mesh &&
        nodes == expected_nodes && providers == expected_providers && rows[1] == expected_tail &&
        (final_image.cw & 0xffff) == 0x007f;
}

static int packets(BYTE* control, const BYTE* ani) {
    for (;;) {
        Request request;
        const auto size = std::fread(&request, 1, sizeof(request), stdin);
        if (!size && std::feof(stdin)) return 0;
        Reply reply{};
        if (size != sizeof(request) || !run(control, ani, request, reply) ||
            std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}

} // namespace effects

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool numeric = std::wcscmp(argv[2], L"--stage-vectors") == 0;
    const bool effects = std::wcscmp(argv[2], L"--effect-vectors") == 0;
    if (!numeric && !effects) return 2;
    const auto ani = reinterpret_cast<const BYTE*>(load_gog_animesh_image(argv[1]));
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!ani || !control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    if (effects) return effects::packets(control, ani);
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(control, ani, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
