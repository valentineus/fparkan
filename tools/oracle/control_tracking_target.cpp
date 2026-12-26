// Control.dll 0x28c40 and 0x28640. Build with x86 MSVC /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Binary requests contain 36 words and replies contain 140 words.
// From an x86 MSVC developer prompt at the repository root
// cl /nologo /std:c++20 /O2 /W4 /WX /MT /EHsc /Fo:target\oracle\control_tracking_target.obj /Fe:target\oracle\control_tracking_target.exe tools\oracle\control_tracking_target.cpp
#include "gog_camera.h"
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Input = std::array<Word, 36>;
using Output = std::array<Word, 140>;
using Triple = std::array<Word, 3>;
using QueueGet = void* (__cdecl*)();
using Register = Word (__stdcall*)(void*, void*, Word, const char*, const char*, Word);
using Lookup = void* (__stdcall*)(void*, Word);
using Locate = void* (__thiscall*)(void*, Word*);
using Track = uint8_t (__thiscall*)(void*);
using MeshGet = void (__stdcall*)(void*, Word, Word, const Word**);

constexpr Word own_id = 0x13000006, target_id = 0x13000000, missing_id = 0x13001234;
constexpr size_t event_base = 32, event_words = 9, max_events = 12;

struct Object {
    const Word* vtable;
    Word id;
    std::array<Word, 16> matrix;
};
struct Parts { const Word* vtable; Word kind, sample; };
struct Motion { const Word* vtable; Triple velocity; };
struct Position { const Word* vtable; const BYTE* control; Triple value; };
struct QueueProxy { const Word* vtable; void* real; };

struct Fixture {
    const Input* input{};
    Output* output{};
    Object* own{};
    Object* target{};
    Parts* first{};
    Parts* second{};
    Motion* motion{};
    Position* position{};
    Lookup lookup{};
    MeshGet mesh_get{};
    Word part_queries{};
    bool overflow{};

    void event(std::array<Word, event_words> words) {
        auto& count = (*output)[31];
        if (count >= max_events) { overflow = true; return; }
        std::memcpy(output->data() + event_base + event_words * count++, words.data(), sizeof(words));
    }
};

static Fixture* current;
static void check_at(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "invalid fixture callback at line %d\n", line); std::abort(); }
}
#define check(ok) check_at((ok), __LINE__)

static Word __fastcall object_id(Object* object) {
    if (current && object == current->own) current->event({1, object->id});
    return object->id;
}
static void __stdcall set_id(Object* object, Word value) { object->id = value; }
static Word __fastcall object_kind(Object*) { return 3; }

static Word __fastcall query(Object* object, Word iid, void** out) {
    if (!current) return 0; // Registration can query the fixture before a case begins.
    check(current && object == current->target);
    const auto& p = *current->input;
    Word reported = 0, present = 0;
    if (iid == 0x20) {
        reported = p[8]; present = p[9];
        if (present) *out = current->position;
    } else if (iid == 0x16) {
        const bool second = current->part_queries++ != 0;
        reported = p[second ? 19 : 16]; present = p[second ? 20 : 17];
        if (present) *out = second ? current->second : current->first;
    } else if (iid == 0x0a) {
        reported = p[22]; present = p[23];
        if (present) *out = current->motion;
    } else std::abort();
    current->event({3, object->id, iid, reported, present});
    return reported;
}

static void* __stdcall lookup(QueueProxy* proxy, Word id) {
    void* result = current->lookup(proxy->real, id);
    check(!result || result == current->target);
    current->event({2, id, result ? 1u : 0u});
    return result;
}

static void __stdcall world_translation(Object* object, Word selector, const Word** out) {
    check(object == current->target && selector == 2);
    const auto& m = object->matrix;
    current->event({5, selector, m[3], m[7], m[11]});
    *out = m.data();
}
static Word __stdcall part_kind(Parts* parts) {
    check(parts == current->first);
    current->event({6, parts->kind});
    return parts->kind;
}
static void __fastcall part_sample(Parts* parts, Word part, Word selector, Word* out) {
    check(parts == current->second && selector == 1);
    current->event({7, part, selector, parts->sample});
    *out = parts->sample;
}
static void __stdcall velocity(Motion* motion, Word selector, const Word** out) {
    check(motion == current->motion && selector == 0x27);
    const auto& v = motion->velocity;
    current->event({8, selector, v[0], v[1], v[2]});
    *out = v.data();
}
static void __fastcall position(Position* position, const Word* key, Word count, Word* out,
                                const BYTE* descriptor) {
    check(position == current->position && count == 2);
    const Word offset = reinterpret_cast<Word>(descriptor) - reinterpret_cast<Word>(position->control);
    check(offset == 0x48000 || offset == 0x48110);
    const auto& v = position->value;
    current->event({4, key[0], key[1], offset == 0x48110 ? 1u : 0u, count, v[0], v[1], v[2]});
    std::memcpy(out, v.data(), sizeof(v));
}
static void __stdcall mesh_get(void* mesh, Word node, Word mode, const Word** out) {
    check(node >= 9 && node <= 11 && mode == 2);
    current->event({9, node - 9, mode, node});
    current->mesh_get(mesh, node, mode, out);
}

static void initialize(Word seeded, Word seed) {
    const uint16_t cw = 0x007f;
    const Word mxcsr = 0x1f80;
    __asm ldmxcsr mxcsr
    __asm fninit
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fninit
    __asm fldcw cw
    if (seeded) { __asm fld dword ptr [seed] }
}
static void unpack(const BYTE* image, Output& out) {
    uint16_t cw, sw, tags;
    std::memcpy(&cw, image, 2); std::memcpy(&sw, image + 4, 2); std::memcpy(&tags, image + 8, 2);
    out[8] = (Word(cw) << 16) | sw; out[9] = tags;
    std::memcpy(out.data() + 10, image + 28, 80);
}

struct Environment {
    BYTE* control;
    const Word* mesh_vtable;
    Object* own;
    Object* target;
    QueueProxy* queue;
    Lookup lookup;
};

static bool run(const Environment& env, const Input& p, Output& out) {
    if (p[0] > 1 || (p[1] != 0 && p[1] != own_id && p[1] != target_id && p[1] != missing_id) ||
        p[30] > 2 || p[34] > 1) return false;
    for (unsigned i : {8u, 9u, 16u, 17u, 19u, 20u, 22u, 23u}) if (p[i] > 1) return false;
    if ((p[8] && !p[9]) || (p[16] && !p[17]) || (p[22] && !p[23])) return false;

    Parts first{nullptr, p[18], 0}, second{nullptr, 0, p[21]};
    std::array<Word, 12> part_vtable{};
    part_vtable[0x0c / 4] = reinterpret_cast<Word>(part_sample);
    part_vtable[0x2c / 4] = reinterpret_cast<Word>(part_kind);
    first.vtable = second.vtable = part_vtable.data();
    std::array<Word, 14> motion_vtable{};
    motion_vtable[0x34 / 4] = reinterpret_cast<Word>(velocity);
    Motion motion{motion_vtable.data(), {p[24], p[25], p[26]}};
    std::array<Word, 4> position_vtable{};
    position_vtable[0x0c / 4] = reinterpret_cast<Word>(position);
    Position pos{position_vtable.data(), env.control, {p[10], p[11], p[12]}};
    auto& target = *env.target;
    target.matrix[3] = p[13]; target.matrix[7] = p[14]; target.matrix[11] = p[15];
    const auto saved_target = target;

    struct Point { const Word* data; Word unused, node; };
    const std::array<Word, 9> center{0, 0, 0, 0, 0, 0, 0, 0x3f800000, 0};
    const std::array<Point, 3> points{{{center.data(), 0, 9}, {center.data(), 0, 10}, {center.data(), 0, 11}}};
    using MeshRow = std::array<Word, 0x130 / 4>;
    alignas(16) std::array<MeshRow, 12> rows{};
    const std::array<Word, 16> matrix{0x3f800000, 0, 0, 0, 0, 0x3f800000, 0, 0,
                                     0, 0, 0x3f800000, 0, 0, 0, 0, 0x3f800000};
    for (unsigned i = 9; i <= 11; ++i) {
        std::memcpy(rows[i].data() + 0x20 / 4, matrix.data(), sizeof(matrix));
        rows[i][(0x20 + 0x0c) / 4] = p[31];
        rows[i][(0x20 + 0x1c) / 4] = p[32];
        rows[i][(0x20 + 0x2c) / 4] = p[33];
    }
    std::array<Word, 16> mesh_methods{};
    std::memcpy(mesh_methods.data(), env.mesh_vtable, sizeof(mesh_methods));
    const auto real_mesh_get = reinterpret_cast<MeshGet>(mesh_methods[0x10 / 4]);
    mesh_methods[0x10 / 4] = reinterpret_cast<Word>(mesh_get);
    std::array<Word, 0x200 / 4> mesh{};
    mesh[0] = reinterpret_cast<Word>(mesh_methods.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(rows.data()); mesh[0x1ac / 4] = 12;
    const std::array<Word, 5> binding{0, 0, p[30], 0, 0};
    const std::array<Word, 5> first_row{0, 0, 0, 0, 0};
    const std::array<Word, 2> table{0, reinterpret_cast<Word>(binding.data())};
    std::array<Word, 0x548 / 4> owner{};
    owner[0x1c / 4] = reinterpret_cast<Word>(env.own);
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    owner[0x40 / 4] = reinterpret_cast<Word>(env.queue);
    owner[0x58 / 4] = reinterpret_cast<Word>(points.data());
    for (unsigned i = 0; i < 3; ++i) {
        owner[0x200 / 4 + i] = p[27 + i];
        owner[0x53c / 4 + i] = 0x3f800000;
    }
    std::array<Word, 0xf0 / 4 + 8> guarded;
    guarded.fill(0x5dabcdf9);
    Word* device = guarded.data() + 4;
    device[0x1c / 4] = reinterpret_cast<Word>(first_row.data());
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());
    device[0x3c / 4] = reinterpret_cast<Word>(owner.data());
    device[0x94 / 4] = p[1]; device[0x98 / 4] = p[2]; device[0xa8 / 4] = p[3];
    for (unsigned i = 0; i < 3; ++i) device[0x9c / 4 + i] = p[5 + i];
    device[0xec / 4] = p[4];
    std::array<Word, 11> destination;
    destination.fill(0x5dabcdf9);
    std::memcpy(destination.data() + 4, p.data() + 5, sizeof(Triple));
    const auto before = guarded;
    const auto owner_before = owner;
    const auto mesh_before = mesh;
    const auto rows_before = rows;
    const auto dest_before = destination;
    Fixture fixture{&p, &out, env.own, env.target, &first, &second, &motion, &pos,
                    env.lookup, real_mesh_get};
    alignas(16) BYTE saved[512], state[108];
    Word mxcsr;
    __asm fxsave saved
    initialize(p[34], p[35]);
    current = &fixture;
    if (p[0] == 0) {
        auto locate = reinterpret_cast<Locate>(env.control + 0x28c40);
        void* result = locate(device, destination.data() + 4);
        check(!result || result == env.target);
        out[0] = result ? 1 : 0;
    } else {
        auto track = reinterpret_cast<Track>(env.control + 0x28640);
        out[0] = track(device);
    }
    __asm stmxcsr mxcsr
    __asm fnsave state
    __asm fxrstor saved
    current = nullptr;
    unpack(state, out); out[30] = mxcsr;
    out[1] = device[0x94 / 4]; out[2] = device[0x98 / 4];
    for (unsigned i = 0; i < 3; ++i) out[3 + i] = p[0] ? device[0x9c / 4 + i] : destination[4 + i];
    out[6] = device[0xec / 4]; out[7] = device[0xa8 / 4];
    auto expected = before;
    if (p[0]) {
        for (unsigned at : {0x94u, 0x98u, 0x9cu, 0xa0u, 0xa4u, 0xecu}) expected[4 + at / 4] = device[at / 4];
    }
    auto expected_dest = dest_before;
    if (!p[0]) for (unsigned i = 4; i < 7; ++i) expected_dest[i] = destination[i];
    return !fixture.overflow && guarded == expected && destination == expected_dest && owner == owner_before &&
           mesh == mesh_before && rows == rows_before && target.vtable == saved_target.vtable &&
           target.id == saved_target.id && target.matrix == saved_target.matrix && (out[8] >> 16) == 0x007f;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto control = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!control) return 3;
    const auto mesh_path = std::filesystem::path(argv[1]).parent_path() / L"AniMesh.dll";
    const auto mesh = load_gog_animesh_image(mesh_path.c_str());
    const auto world = GetModuleHandleW(L"World3D.dll");
    if (!mesh || !world) return 4;
    const auto* mesh_vtable = reinterpret_cast<const Word*>(reinterpret_cast<Word>(mesh) + 0x2057c);
    if (mesh_vtable[0x10 / 4] != reinterpret_cast<Word>(mesh) + 0x5320) return 5;
    const auto create_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "CreateQueue"));
    const auto get_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "GetQueue"));
    if (!create_queue || !get_queue) return 6;
    void* queue = create_queue();
    if (!queue || queue != get_queue()) return 7;
    const auto* queue_vtable = *static_cast<const Word* const*>(queue);
    if (queue_vtable[2] != reinterpret_cast<Word>(world) + 0x55f0 ||
        queue_vtable[0x2c / 4] != reinterpret_cast<Word>(world) + 0x7860) return 8;
    const auto register_target = reinterpret_cast<Register>(queue_vtable[2]);
    const auto real_lookup = reinterpret_cast<Lookup>(queue_vtable[0x2c / 4]);
    std::array<Word, 12> object_vtable{};
    object_vtable[0] = reinterpret_cast<Word>(query);
    object_vtable[0x20 / 4] = reinterpret_cast<Word>(world_translation);
    object_vtable[0x24 / 4] = reinterpret_cast<Word>(object_id);
    object_vtable[0x28 / 4] = reinterpret_cast<Word>(set_id);
    object_vtable[0x2c / 4] = reinterpret_cast<Word>(object_kind);
    Object own{object_vtable.data(), own_id, {}}, target{object_vtable.data(), 0, {}};
    if (!register_target(queue, &target, 0, nullptr, nullptr, 0) || target.id != target_id ||
        real_lookup(queue, target.id) != &target) return 9;
    std::array<Word, 12> proxy_vtable{};
    proxy_vtable[0x2c / 4] = reinterpret_cast<Word>(lookup);
    QueueProxy proxy{proxy_vtable.data(), queue};
    Environment env{reinterpret_cast<BYTE*>(control), mesh_vtable, &own, &target, &proxy, real_lookup};
    Input input;
    for (;;) {
        const size_t count = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        Output output{};
        if (count != sizeof(input) || !run(env, input, output)) return 10;
        if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) return 11;
    }
    FreeLibrary(mesh); FreeLibrary(control);
    return std::fflush(stdout) == 0 ? 0 : 12;
}
