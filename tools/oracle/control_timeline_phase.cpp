// Control.dll 0x27470, synthetic phase and clock inputs. Build in an x86 MSVC prompt
// with /std:c++20 /O2 /W4 /WX /MT /EHsc. Each stdin packet is 44 little-endian
// words, and each stdout packet is 50 words. Diagnostics go to stderr.
// Input words 0..5 are mode, flags, complement, hold-end, accepted-pose, delta-ms.
// 6..10 are clock start/end/inverse and owner start/end. 11..19 are raw XYZ,
// cache XYZ, cache elapsed, validity and readiness. 20..27 are two rows of
// current/previous/target/wrap. 28..37 are two bindings of initial/rate/span/
// effective flags/authored flags. 38..40 are seed enable, seed and MXCSR.
// 41..43 are the synthetic pose's world position when accepted-pose is set.
// Output words 0..13 are flags, mode, raw XYZ, cache XYZ, elapsed, validity,
// readiness and clock start/end/inverse. 14..21 are the two rows. 22..23 are
// CW:SW and full tags, 24..43 are the FNSAVE register bytes, 44..49 are MXCSR,
// errno, target ID/part and cached ID/part.
#include "gog_camera.h"
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Input = std::array<Word, 44>;
using Output = std::array<Word, 50>;
using Device = std::array<Word, 0x184 / 4>;
using Update = void (__thiscall*)(void*, Word);
static_assert(sizeof(void*) == 4 && sizeof(Input) == 176 && sizeof(Output) == 200);

template<class T> static Word address(T ptr) { return reinterpret_cast<Word>(ptr); }

using QueueGet = void* (__cdecl*)();
using Register = Word (__stdcall*)(void*, void*, Word, const char*, const char*, Word);
using Lookup = void* (__stdcall*)(void*, Word);
using MeshGet = void (__stdcall*)(void*, Word, Word, const Word**);
constexpr Word own_id = 0x13000006, target_id = 0x13000000, target_part = 7;

struct Object { const Word* vtable; Word id; };
struct Position { const Word* vtable; const BYTE* control; std::array<Word, 3> value; };
struct QueueProxy { const Word* vtable; void* real; };
struct Point { const Word* data; Word unused, node; };
struct Environment {
    BYTE* control;
    const Word* mesh_vtable;
    QueueProxy* queue;
    Lookup lookup;
    Object* own;
    Object* target;
};
struct Callbacks {
    const Environment* env;
    Position* position;
    void* mesh;
    MeshGet mesh_get;
    std::array<Word, 6> events{};
    size_t count = 0;

    void event(Word value) {
        if (count >= events.size()) std::abort();
        events[count++] = value;
    }
};
static Callbacks* active;
static void require_at(bool condition, int line) {
    if (!condition) { std::fprintf(stderr, "invalid pose callback at line %d\n", line); std::abort(); }
}
#define require(condition) require_at((condition), __LINE__)

static Word __fastcall object_id(Object* object) { return object->id; }
static void __stdcall set_id(Object* object, Word id) { object->id = id; }
static Word __fastcall object_kind(Object*) { return 3; }
static Word __fastcall query(Object* object, Word iid, void** out) {
    if (!active) return 0; // The queue may query during registration.
    require(object == active->env->target && (iid == 0x20 || iid == 0x16));
    active->event(iid);
    if (iid == 0x20) { *out = active->position; return 1; }
    return 0;
}
static void __fastcall read_position(Position* position, const Word* key, Word count,
                                      Word* out, const BYTE* descriptor) {
    require(active && position == active->position && count == 2 && key[0] == target_id &&
            key[1] == target_part && descriptor == position->control + 0x48110);
    active->event(0x100);
    std::memcpy(out, position->value.data(), sizeof(position->value));
}
static void* __stdcall lookup(QueueProxy* proxy, Word id) {
    require(active && proxy == active->env->queue && id == target_id);
    void* result = active->env->lookup(proxy->real, id);
    require(result == active->env->target);
    return result;
}
static void __stdcall mesh_get(void* mesh, Word node, Word mode, const Word** out) {
    require(active && mesh == active->mesh && node < 2 && mode == 0);
    active->event(0x300 + node);
    active->mesh_get(mesh, node, mode, out);
}

static void initialize(Word seed_enabled, Word seed, Word mxcsr) {
    const std::uint16_t cw = 0x007f;
    __asm ldmxcsr mxcsr
    __asm fninit
    // Write all physical registers before clearing the tags. FNSAVE also
    // records the bytes of registers whose tags are empty.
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
    if (seed_enabled) { __asm fld dword ptr [seed] }
}

static bool run(const Environment& env, const Input& in, Output& out) {
    if (in[2] > 1 || in[3] > 1 || in[4] > 1 || (in[4] && in[0] != 0x400) || in[38] > 1)
        return false;

    alignas(16) std::array<Word, 4 + 0x184 / 4 + 4> guarded{};
    guarded.fill(0x5dabcdf9);
    Word* device = guarded.data() + 4;
    std::memset(device, 0, sizeof(Device));
    std::array<Word, 0x5c4 / 4> owner{};
    std::array<Word, 0x64 / 4> hold{};
    std::array<Word, 3> desc{0x5c5c5c5c, 0x63636363, in[2] ? 0x04000000u : 0u};
    std::array<Word, 4 + 2 * 5 + 4> guarded_rows{};
    guarded_rows.fill(0x5dabcdf9);
    Word* rows = guarded_rows.data() + 4;
    std::array<std::array<Word, 9>, 2> authored{};
    std::array<std::array<Word, 5>, 4> bindings{};
    std::array<Word, 2> table{0x11223344, address(bindings.data())};
    std::array<std::array<Word, 9>, 2> point_data{};
    constexpr Word one = 0x3f800000;
    point_data[0][3] = 0x3e800000; point_data[0][4] = 0xbe000000;
    point_data[0][5] = one; point_data[0][7] = 0x3e800000; point_data[0][8] = one;
    point_data[1][3] = 0x3e800000; point_data[1][4] = 0x3f000000;
    point_data[1][5] = one; point_data[1][6] = one;
    const std::array<Point, 2> points{{{point_data[0].data(), 0, 0},
                                       {point_data[1].data(), 0, 1}}};
    using MeshRow = std::array<Word, 0x130 / 4>;
    alignas(16) std::array<MeshRow, 2> mesh_rows{};
    constexpr std::array<Word, 16> identity{one, 0, 0, 0, 0, one, 0, 0,
                                             0, 0, one, 0, 0, 0, 0, one};
    for (auto& row : mesh_rows) {
        std::memcpy(row.data() + 0x20 / 4, identity.data(), sizeof(identity));
        std::memcpy(row.data() + 0x60 / 4, identity.data(), sizeof(identity));
    }
    std::array<Word, 16> mesh_methods{};
    std::memcpy(mesh_methods.data(), env.mesh_vtable, sizeof(mesh_methods));
    const auto real_mesh_get = reinterpret_cast<MeshGet>(mesh_methods[0x10 / 4]);
    mesh_methods[0x10 / 4] = address(mesh_get);
    std::array<Word, 0x200 / 4> mesh{};
    mesh[0] = address(mesh_methods.data());
    mesh[0x1a8 / 4] = address(mesh_rows.data()); mesh[0x1ac / 4] = 2;
    std::array<Word, 4> position_methods{};
    position_methods[0x0c / 4] = address(read_position);
    Position position{position_methods.data(), env.control, {in[41], in[42], in[43]}};
    Callbacks callbacks{&env, &position, mesh.data(), real_mesh_get};
    for (unsigned i = 0; i < 2; ++i) {
        const unsigned r = 20 + i * 4, b = 28 + i * 5;
        rows[i * 5] = 2 + i;
        for (unsigned j = 0; j < 4; ++j) rows[i * 5 + j + 1] = in[r + j];
        authored[i][3] = in[b];
        authored[i][6] = in[b + 1];
        authored[i][7] = in[b + 2];
        authored[i][8] = in[b + 4];
        bindings[2 + i][0] = address(authored[i].data());
        bindings[2 + i][2] = 0; bindings[2 + i][3] = 1;
        bindings[2 + i][4] = in[b + 3];
    }
    owner[0x1c / 4] = address(env.own);
    owner[0x20 / 4] = address(mesh.data());
    owner[0x40 / 4] = address(env.queue);
    owner[0x58 / 4] = address(points.data());
    owner[0x244 / 4] = one;
    std::memcpy(owner.data() + 0x264 / 4, identity.data(), sizeof(identity));
    owner[0x53c / 4] = owner[0x540 / 4] = owner[0x544 / 4] = one;
    owner[0xd8 / 4] = in[9];
    owner[0xdc / 4] = in[10];
    owner[0x46c / 4] = address(hold.data());
    hold[0x60 / 4] = in[3];
    device[0x0c / 4] = in[6]; device[0x10 / 4] = in[7]; device[0x14 / 4] = in[8];
    device[0x1c / 4] = address(rows); device[0x20 / 4] = 2;
    device[0x28 / 4] = address(table.data()); device[0x2c / 4] = 0x12345601;
    device[0x34 / 4] = in[1]; device[0x3c / 4] = address(owner.data());
    device[0x40 / 4] = address(mesh.data());
    device[0x48 / 4] = address(desc.data()); device[0x50 / 4] = in[0];
    device[0x94 / 4] = in[4] ? target_id : 0;
    device[0x98 / 4] = in[4] ? target_part : 0xfffffffe;
    for (unsigned i = 0; i < 3; ++i) {
        device[0x9c / 4 + i] = in[11 + i];
        device[0xb8 / 4 + i] = in[14 + i];
    }
    device[0xb0 / 4] = device[0x94 / 4]; device[0xb4 / 4] = device[0x98 / 4];
    device[0xe4 / 4] = in[17]; device[0xec / 4] = in[18]; device[0xf0 / 4] = in[19];
    // +0xcc stays zero. No external device callbacks are reachable.
    const auto before = guarded;
    const auto before_rows = guarded_rows;
    const auto before_owner = owner;
    const auto before_hold = hold;
    const auto before_desc = desc;
    const auto before_authored = authored;
    const auto before_bindings = bindings;
    const auto before_table = table;
    const auto before_mesh = mesh;
    const auto before_mesh_rows = mesh_rows;
    const auto before_mesh_methods = mesh_methods;
    const auto before_point_data = point_data;
    Word* const native_errno = reinterpret_cast<Word*>(env.control + 0x4957c);
    const Word old_errno = *native_errno;
    *native_errno = 0x12345678;
    alignas(16) BYTE saved[512], state[108];
    Word mxcsr;
    __asm fxsave saved
    Word mxcsr_mask;
    std::memcpy(&mxcsr_mask, saved + 28, sizeof(mxcsr_mask));
    if (!mxcsr_mask) mxcsr_mask = 0x0000ffbf;
    if (in[40] & ~mxcsr_mask) { *native_errno = old_errno; return false; }
    initialize(in[38], in[39], in[40]);
    const auto update = reinterpret_cast<Update>(env.control + 0x27470);
    active = &callbacks;
    update(device, in[5]);
    __asm stmxcsr mxcsr
    __asm fnsave state
    __asm fxrstor saved
    active = nullptr;
    out[45] = *native_errno;
    *native_errno = old_errno;

    out[0] = device[0x34 / 4]; out[1] = device[0x50 / 4];
    for (unsigned i = 0; i < 3; ++i) {
        out[2 + i] = device[0x9c / 4 + i];
        out[5 + i] = device[0xb8 / 4 + i];
        out[11 + i] = device[0x0c / 4 + i];
    }
    out[8] = device[0xe4 / 4]; out[9] = device[0xec / 4]; out[10] = device[0xf0 / 4];
    for (unsigned i = 0; i < 2; ++i)
        for (unsigned j = 0; j < 4; ++j) out[14 + 4 * i + j] = rows[5 * i + j + 1];
    std::uint16_t cw, sw, tags;
    std::memcpy(&cw, state, 2); std::memcpy(&sw, state + 4, 2);
    std::memcpy(&tags, state + 8, 2);
    out[22] = (Word(cw) << 16) | sw; out[23] = tags;
    std::memcpy(out.data() + 24, state + 28, 80);
    out[44] = mxcsr;
    out[46] = device[0x94 / 4]; out[47] = device[0x98 / 4];
    out[48] = device[0xb0 / 4]; out[49] = device[0xb4 / 4];

    // Only these phase words and the previous/target words of the two rows
    // may change. Compare the entire allocation, including its canaries.
    auto expected = before;
    for (unsigned offset : {0x0cu, 0x10u, 0x34u, 0x9cu, 0xa0u, 0xa4u,
                            0xb8u, 0xbcu, 0xc0u, 0xe4u, 0xecu, 0xf0u})
        expected[4 + offset / 4] = device[offset / 4];
    auto expected_rows = before_rows;
    for (unsigned i = 0; i < 2; ++i) {
        expected_rows[4 + i * 5 + 2] = rows[i * 5 + 2];
        expected_rows[4 + i * 5 + 3] = rows[i * 5 + 3];
    }
    constexpr std::array<Word, 6> expected_events{0x20, 0x100, 0x16, 0x16, 0x300, 0x301};
    return cw == 0x007f && guarded == expected && guarded_rows == expected_rows &&
        owner == before_owner && hold == before_hold && desc == before_desc &&
        authored == before_authored && bindings == before_bindings && table == before_table &&
        mesh == before_mesh && mesh_rows == before_mesh_rows && mesh_methods == before_mesh_methods &&
        point_data == before_point_data &&
        (in[4] ? callbacks.count == expected_events.size() && callbacks.events == expected_events
               : callbacks.count == 0);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    const auto mesh_module = load_gog_animesh_image(
        (std::filesystem::path(argv[1]).parent_path() / L"AniMesh.dll").c_str());
    const auto world = GetModuleHandleW(L"World3D.dll");
    if (!mesh_module || !world) return 4;
    const auto* mesh_vtable = reinterpret_cast<const Word*>(address(mesh_module) + 0x2057c);
    if (mesh_vtable[0x10 / 4] != address(mesh_module) + 0x5320) return 5;
    const auto create_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "CreateQueue"));
    const auto get_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "GetQueue"));
    if (!create_queue || !get_queue) return 6;
    void* queue = create_queue();
    if (!queue || queue != get_queue()) return 7;
    const auto* queue_vtable = *static_cast<const Word* const*>(queue);
    if (queue_vtable[2] != address(world) + 0x55f0 ||
        queue_vtable[0x2c / 4] != address(world) + 0x7860) return 8;
    const auto register_target = reinterpret_cast<Register>(queue_vtable[2]);
    const auto real_lookup = reinterpret_cast<Lookup>(queue_vtable[0x2c / 4]);
    std::array<Word, 12> object_methods{};
    object_methods[0] = address(query); object_methods[0x24 / 4] = address(object_id);
    object_methods[0x28 / 4] = address(set_id); object_methods[0x2c / 4] = address(object_kind);
    Object own{object_methods.data(), own_id}, target{object_methods.data(), 0};
    if (!register_target(queue, &target, 0, nullptr, nullptr, 0) || target.id != target_id ||
        real_lookup(queue, target_id) != &target) return 9;
    std::array<Word, 12> queue_methods{};
    queue_methods[0x2c / 4] = address(lookup);
    QueueProxy proxy{queue_methods.data(), queue};
    const Environment env{reinterpret_cast<BYTE*>(module), mesh_vtable, &proxy, real_lookup,
                          &own, &target};
    Input in;
    for (;;) {
        const size_t count = std::fread(in.data(), 1, sizeof(in), stdin);
        if (!count && std::feof(stdin)) break;
        Output out{};
        if (count != sizeof(in) || !run(env, in, out)) {
            std::fprintf(stderr, "invalid phase packet or native state\n");
            return 4;
        }
        if (std::fwrite(out.data(), 1, sizeof(out), stdout) != sizeof(out)) return 10;
    }
    FreeLibrary(mesh_module); FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 11;
}
