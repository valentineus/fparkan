// Control.dll 0x27470, 0x28130 and 0x2a160, with the real World3D queue
// and AniMesh matrix getter behind recording proxies. Build for x86 with
// /std:c++20 /O2 /W4 /WX /MT /EHsc. Packets are little-endian DWORDs.
// Input has 24 words, output 119 words. Input is mode, auxiliary count, row
// count, rejected part, second lookup miss, cached pair, row flag mask, gravity,
// secondary-0 presence and weight, three speeds, three coefficients, three
// first and three second selector answers, seed presence and seed bits.
// The flag mask sets row 2 link, row 3 inherit, row 2 inherit and parent
// row 1 flags 2 in bits 0..3. Bits 4..7 select a new owner deadline,
// nonidentity quaternion, translated body matrix and complement respectively.
// Output is clock (3), raw and cached XYZ (3 each),
// elapsed, validity, readiness, flags, target and cached pairs, five rows of
// current/previous/target/wrap, three eight-word auxiliary results, x87 state
// (CW/SW, tags, 80 register bytes), MXCSR, scratch, errno, event count and 32
// event words. The fixed geometry and initial state follow the turret fixture.
// Pointers are always local to the process.
#include "gog_camera.h"
#include "gog_animesh.h"
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using QueueGet = void* (__cdecl*)();
using Register = Word (__stdcall*)(void*, void*, Word, const char*, const char*, Word);
using Lookup = void* (__stdcall*)(void*, Word);
using Update = void (__thiscall*)(void*, Word);
using ConstructWeapon = void* (__thiscall*)(void*);
using MeshGetter = void (__stdcall*)(void*, Word, Word, const Word**);
constexpr Word bits(float value) { return std::bit_cast<Word>(value); }
static_assert(sizeof(void*) == 4);

struct Parts { const Word* vtable; Word kind, sample; };
struct Motion { const Word* vtable; std::array<Word, 3> velocity; };
struct Object { const Word* vtable; Word id, kind; std::array<Word, 16> matrix; Parts* parts; Motion* motion; };
struct QueueProxy { const Word* vtable; void* real; Lookup lookup; Word calls; bool miss_second; };
struct TerrainProxy { const Word* vtable; Word gravity; };
using Auxiliary = std::array<Word, 0x184 / 4>;

static std::array<Word, 32> events;
static size_t event_count;
static bool overflow;
static MeshGetter real_mesh_get;
static std::array<Auxiliary, 3>* active_aux;
static std::array<Word, 3> selector_count;
static std::array<Word, 3> initial_aux_170;
static const Word* selector_input;
static const Word* active_device;
static bool callback_error;

static void record(Word value) {
    if (event_count == events.size()) { overflow = true; return; }
    events[event_count++] = value;
}
static Word __fastcall query(Object* object, Word iid, void** out) {
    record(iid);
    if (iid == 0x16 && object->parts) { *out = object->parts; return 1; }
    if (iid == 0x0a && object->motion) { *out = object->motion; return 1; }
    return 0;
}
static Word __fastcall id(Object* object) { return object->id; }
static Word __fastcall kind(Object* object) { return object->kind; }
static void __stdcall set_id(Object* object, Word value) { object->id = value; }
static void __stdcall read_matrix(Object* object, Word selector, const Word** out) {
    if (selector != 2) std::abort();
    record(0x20000002); *out = object->matrix.data();
}
static Word __stdcall part_kind(Parts* parts) { record(0x2c); return parts->kind; }
static void __fastcall read_part(Parts* parts, Word part, Word selector, Word* out) {
    if (part != 7 || selector != 1) std::abort();
    record(0x16000007); *out = parts->sample;
}
static void __stdcall read_motion(Motion* motion, Word property, const Word** out) {
    if (property != 0x27) std::abort();
    record(0x0a000027); *out = motion->velocity.data();
}
static void* __stdcall locate(QueueProxy* proxy, Word key) {
    ++proxy->calls;
    void* result = proxy->miss_second && proxy->calls == 2 ? nullptr : proxy->lookup(proxy->real, key);
    record((result ? 0x51000000u : 0x50000000u) | proxy->calls);
    return result;
}
static void __stdcall gravity(TerrainProxy* terrain, const Word** result) {
    record(0x52000010); *result = &terrain->gravity;
}
static void __stdcall get_mesh(void* mesh, Word node, Word mode, const Word** result) {
    if (node > 1 || (mode != 0 && mode != 2)) std::abort();
    record(0x53000000 | (mode << 8) | node);
    real_mesh_get(mesh, node, mode, result);
}
// The native caller consumes the float in ST(0). Each weapon has two
// independent selector-9 answers, including when both calls occur in 2a160.
static float __fastcall selector(Word* row, Word, Word property) {
    if (property != 9 || !active_aux) std::abort();
    size_t i = 0;
    while (i < active_aux->size() && row != (*active_aux)[i].data()) ++i;
    if (i == active_aux->size() || selector_count[i] >= 2) std::abort();
    record(0x54000000u + static_cast<Word>(i));
    if (selector_count[i] == 1) {
        // FCOMP +0 sets C0 for a negative nonzero value or an unordered
        // value. Inspect the bits without changing the live x87 state.
        const Word first = selector_input[16 + i], magnitude = first & 0x7fffffffu;
        const bool clear_pair = active_device[0x50 / 4] == 0x200 &&
            (magnitude > 0x7f800000u || ((first >> 31) && magnitude != 0));
        const Word expected_id = clear_pair ? 0 : active_device[0x94 / 4];
        const Word expected_part = clear_pair ? 0xfffffffeu : active_device[0x98 / 4];
        if (row[0x108 / 4] != expected_id || row[0x10c / 4] != expected_part ||
            row[0x110 / 4] != 1 || row[0x114 / 4] != 0 || row[0x11c / 4] != 2 ||
            row[0x17c / 4] != 0 || row[0x170 / 4] != initial_aux_170[i]) callback_error = true;
    }
    const Word value = selector_input[(selector_count[i]++ ? 19 : 16) + i];
    return std::bit_cast<float>(value);
}

using Input = std::array<Word, 24>;
using Output = std::array<Word, 119>;
static_assert(sizeof(Input) == 96 && sizeof(Output) == 476);

static bool run(const Input& in, Output& out, Update update, ConstructWeapon construct,
                const Word* mesh_vtable, void* real_queue, Lookup real_lookup,
                Object& owner_object, Object& target, Parts& negative,
                Word& scratch, Word& errno_cell) {
    if (in[1] > 3 || in[2] < 2 || in[2] > 5 || in[3] > 1 || in[4] > 1 ||
        in[5] > 1 || in[6] > 255 || in[8] > 1 || in[22] > 1 ||
        (in[0] != 0x100 && in[0] != 0x200 && in[0] != 0x400 && in[0] != 0x777)) return false;
    // The native loop advances the auxiliary cursor only for ordinary rows.
    // A zero auxiliary count bypasses the entire loop.
    Word ordinary = 0;
    for (Word i = 2; i < in[2]; ++i)
        if (!(i == 2 && (in[6] & 5)) && !(i == 3 && (in[6] & 2))) ++ordinary;
    if (in[1] && ordinary > in[1]) return false;
    const std::array<Word, 16> identity{bits(1), 0, 0, 0, 0, bits(1), 0, 0,
                                        0, 0, bits(1), 0, 0, 0, 0, bits(1)};
    std::array<Word, 12> queue_methods{};
    queue_methods[0x2c / 4] = reinterpret_cast<Word>(locate);
    QueueProxy queue{queue_methods.data(), real_queue, real_lookup, 0, in[4] != 0};
    std::array<Word, 5> terrain_methods{};
    terrain_methods[0x10 / 4] = reinterpret_cast<Word>(gravity);
    TerrainProxy terrain{terrain_methods.data(), in[7]};
    std::array<Word, 16> mesh_methods{};
    std::memcpy(mesh_methods.data(), mesh_vtable, sizeof(mesh_methods));
    real_mesh_get = reinterpret_cast<MeshGetter>(mesh_methods[0x10 / 4]);
    mesh_methods[0x10 / 4] = reinterpret_cast<Word>(get_mesh);
    using MeshRow = std::array<Word, 0x130 / 4>;
    alignas(16) std::array<MeshRow, 2> mesh_rows{};
    for (auto& row : mesh_rows) for (unsigned offset : {0x20u, 0x60u})
        std::memcpy(row.data() + offset / 4, identity.data(), sizeof(identity));
    std::array<Word, 0x200 / 4> mesh{};
    mesh[0] = reinterpret_cast<Word>(mesh_methods.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(mesh_rows.data()); mesh[0x1ac / 4] = 2;
    struct Cpt { const Word* words; Word flags, node; };
    const std::array<Word, 9> origin{0, 0, 0, bits(.25f), bits(-.125f), bits(1), 0, 0, bits(1)};
    const std::array<Word, 9> from{0, 0, 0, bits(.25f), bits(.5f), bits(1), bits(1), 0, 0};
    const std::array<Cpt, 2> points{{{origin.data(), 0, 0}, {from.data(), 0, 1}}};
    std::array<Word, 0x548 / 4> owner{};
    owner[0x1c / 4] = reinterpret_cast<Word>(&owner_object);
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    owner[0x40 / 4] = reinterpret_cast<Word>(&queue);
    owner[0x44 / 4] = reinterpret_cast<Word>(&terrain);
    owner[0x58 / 4] = reinterpret_cast<Word>(points.data());
    owner[0xd8 / 4] = bits(1000); owner[0xdc / 4] = in[6] & 0x10 ? bits(1080) : bits(1040);
    owner[0x244 / 4] = bits(1);
    if (in[6] & 0x20) {
        owner[0x244 / 4] = bits(.70710677f);
        owner[0x250 / 4] = bits(.70710677f);
    }
    std::memcpy(owner.data() + 0x264 / 4, identity.data(), sizeof(identity));
    if (in[6] & 0x40) {
        owner[(0x264 + 3 * 4) / 4] = bits(.375f);
        owner[(0x264 + 7 * 4) / 4] = bits(-.25f);
        owner[(0x264 + 11 * 4) / 4] = bits(.5f);
    }
    std::array<Word, 0x64 / 4> hold{}; hold[0x60 / 4] = in[6] & 0x10 ? 0 : 1;
    owner[0x46c / 4] = reinterpret_cast<Word>(hold.data());
    owner[0x53c / 4] = owner[0x540 / 4] = owner[0x544 / 4] = bits(1);
    using Row = std::array<Word, 5>;
    std::array<Row, 5> rows{}, bindings{};
    std::array<std::array<Word, 9>, 5> authored{};
    for (Word i = 0; i < rows.size(); ++i) {
        rows[i] = {i, bits(.125f), bits(.25f), bits(.375f), i == 0 ? 1u : 0u};
        authored[i][3] = i == 0 ? bits(.5f) : (i == 1 ? bits(.125f) : bits(.0625f));
        authored[i][6] = bits(.6f); authored[i][7] = i == 0 ? 0x40c8f5c3 : 0x3fc90f4f;
        bindings[i] = {reinterpret_cast<Word>(authored[i].data()), i, 0, 1, i == 0 ? 3u : 0u};
    }
    if (in[6] & 1) bindings[2][4] |= 0x40;
    if (in[6] & 2) bindings[3][4] |= 0x2000;
    if (in[6] & 4) bindings[2][4] |= 0x2000;
    if (in[6] & 8) bindings[1][4] = 2;
    const std::array<Word, 2> table{0, reinterpret_cast<Word>(bindings.data())};
    const std::array<Word, 3> descriptor{1, 0, in[6] & 0x80 ? 0x04000000u : 0u};
    std::array<Auxiliary, 3> auxiliaries{};
    std::array<Word, 3> aux_ptrs{}, secondaries{};
    std::array<Word, 0x98 / 4> secondary{};
    secondary[0x94 / 4] = in[9];
    if (in[8]) secondaries[0] = reinterpret_cast<Word>(secondary.data());
    // Copy the native virtual slots used by this path and replace only +10.
    std::array<std::array<Word, 5>, 3> selector_methods{};
    for (Word i = 0; i < in[1]; ++i) {
        auto& row = auxiliaries[i];
        if (construct(row.data()) != row.data()) return false;
        const auto* native_methods = reinterpret_cast<const Word*>(row[0]);
        if (!native_methods) return false;
        std::memcpy(selector_methods[i].data(), native_methods, sizeof(selector_methods[i]));
        selector_methods[i][0x10 / 4] = reinterpret_cast<Word>(selector);
        row[0] = reinterpret_cast<Word>(selector_methods[i].data());
        row[0x78 / 4] = i == 0 ? bits(-1) : (i == 1 ? 0x7fc04321 : bits(1));
        row[0x94 / 4] = in[10 + i]; row[0x98 / 4] = in[13 + i];
        row[0x118 / 4] = 0x123456a5; row[0x17c / 4] = 0x55aa4213;
        initial_aux_170[i] = row[0x170 / 4];
        aux_ptrs[i] = reinterpret_cast<Word>(row.data());
    }
    std::array<Word, 0x184 / 4> device{};
    device[0x0c / 4] = bits(1000); device[0x10 / 4] = bits(1040); device[0x14 / 4] = bits(.025f);
    device[0x1c / 4] = reinterpret_cast<Word>(rows.data()); device[0x20 / 4] = in[2];
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());
    device[0x3c / 4] = reinterpret_cast<Word>(owner.data());
    device[0x48 / 4] = reinterpret_cast<Word>(descriptor.data()); device[0x50 / 4] = in[0];
    device[0x94 / 4] = target.id; device[0x98 / 4] = 7;
    device[0x9c / 4] = bits(.25f); device[0xa0 / 4] = bits(.125f); device[0xa4 / 4] = bits(1);
    device[0xa8 / 4] = bits(10); device[0xc8 / 4] = reinterpret_cast<Word>(aux_ptrs.data());
    device[0xcc / 4] = in[1]; device[0xd8 / 4] = reinterpret_cast<Word>(secondaries.data());
    if (in[5]) { device[0xb0 / 4] = target.id; device[0xb4 / 4] = 7; }
    target.parts = in[3] ? &negative : nullptr;
    events.fill(0); event_count = 0; overflow = false; callback_error = false;
    selector_count.fill(0); active_aux = &auxiliaries; selector_input = in.data();
    active_device = device.data();
    auto before_device = device;
    auto before_rows = rows;
    auto before_aux = auxiliaries;
    const auto before_owner = owner;
    const auto before_mesh = mesh;
    const auto before_mesh_rows = mesh_rows;

    Word mxcsr = 0x1f80, out_mxcsr, fpu_image[27]{0x007f, 0, 0xffff};
    const Word saved_scratch = scratch, saved_errno = errno_cell;
    scratch = 0x76543210; errno_cell = 0x12345678;
    alignas(16) BYTE host_state[512];
    const Word seed = in[23];
    __asm fxsave host_state
    __asm frstor fpu_image
    __asm ldmxcsr mxcsr
    if (in[22]) { __asm fld dword ptr seed }
    // Under /arch:IA32 a float argument passed through bits() here can
    // generate FLD/FSTP after FRSTOR. Even a balanced pair overwrites the
    // payload of an empty ST slot before the DLL sees the input.
    constexpr Word elapsed = bits(16.0f);
    update(device.data(), elapsed);
    __asm stmxcsr out_mxcsr
    __asm fnsave fpu_image
    __asm fxrstor host_state
    const Word out_scratch = scratch, out_errno = errno_cell;
    scratch = saved_scratch; errno_cell = saved_errno; active_aux = nullptr; active_device = nullptr;
    if (overflow || callback_error || (fpu_image[0] & 0xffff) != 0x007f ||
        (fpu_image[1] & 0x3800 && !in[22])) return false;

    out.fill(0);
    for (Word i = 0; i < 3; ++i) {
        out[i] = device[(0x0c + 4 * i) / 4];
        out[3 + i] = device[(0x9c + 4 * i) / 4];
        out[6 + i] = device[(0xb8 + 4 * i) / 4];
    }
    out[9] = device[0xe4 / 4]; out[10] = device[0xec / 4]; out[11] = device[0xf0 / 4];
    out[12] = device[0x34 / 4];
    for (Word i = 0; i < 2; ++i) {
        out[13 + i] = device[(0x94 + 4 * i) / 4]; out[15 + i] = device[(0xb0 + 4 * i) / 4];
    }
    for (Word i = 0; i < rows.size(); ++i)
        for (Word j = 0; j < 4; ++j) out[17 + 4 * i + j] = rows[i][j + 1];
    constexpr Word fields[]{0x108, 0x10c, 0x110, 0x114, 0x118, 0x11c, 0x170, 0x17c};
    for (Word i = 0; i < in[1]; ++i)
        for (Word j = 0; j < std::size(fields); ++j) out[37 + 8 * i + j] = auxiliaries[i][fields[j] / 4];
    out[61] = ((fpu_image[0] & 0xffff) << 16) | (fpu_image[1] & 0xffff);
    out[62] = fpu_image[2] & 0xffff;
    std::memcpy(out.data() + 63, fpu_image + 7, 80);
    out[83] = out_mxcsr; out[84] = out_scratch; out[85] = out_errno;
    out[86] = static_cast<Word>(event_count);
    std::memcpy(out.data() + 87, events.data(), event_count * sizeof(Word));
    for (Word field : {0x10u, 0x34u, 0x94u, 0x98u, 0x9cu, 0xa0u, 0xa4u,
                       0xb0u, 0xb4u, 0xb8u, 0xbcu, 0xc0u, 0xe4u, 0xecu, 0xf0u})
        before_device[field / 4] = device[field / 4];
    for (Word i = 0; i < in[2]; ++i) {
        before_rows[i][2] = rows[i][2]; before_rows[i][3] = rows[i][3];
        if (i >= 2 && (in[6] & 8)) before_rows[i][1] = rows[i][1];
    }
    for (Word i = 0; i < in[1]; ++i) {
        for (Word field : {0x108u, 0x10cu, 0x110u, 0x114u, 0x11cu, 0x170u, 0x17cu})
            before_aux[i][field / 4] = auxiliaries[i][field / 4];
        before_aux[i][0x118 / 4] = (before_aux[i][0x118 / 4] & 0xffffff00u) | (auxiliaries[i][0x118 / 4] & 0xff);
    }
    return before_device == device && before_rows == rows && before_aux == auxiliaries &&
           before_owner == owner && before_mesh == mesh && before_mesh_rows == mesh_rows;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto control = load_gog_camera_image(argv[1], GogCameraImage::control);
    const auto mesh = load_gog_animesh_image((std::filesystem::path(argv[1]).parent_path() / L"AniMesh.dll").c_str());
    const auto world = GetModuleHandleW(L"World3D.dll"), ngi = GetModuleHandleW(L"Ngi32.dll");
    if (!control || !mesh || !world || !ngi) return 3;
    const auto get = reinterpret_cast<QueueGet>(GetProcAddress(world, "CreateQueue"));
    if (!get) return 3;
    void* queue = get();
    if (!queue) return 3;
    const auto* methods = *static_cast<const Word* const*>(queue);
    if (methods[2] != reinterpret_cast<Word>(world) + 0x55f0 ||
        methods[0x2c / 4] != reinterpret_cast<Word>(world) + 0x7860) return 3;
    const auto reg = reinterpret_cast<Register>(methods[2]);
    const auto lookup = reinterpret_cast<Lookup>(methods[0x2c / 4]);
    std::array<Word, 12> object{}, parts{};
    std::array<Word, 14> motion{};
    object[0] = reinterpret_cast<Word>(query); object[0x20 / 4] = reinterpret_cast<Word>(read_matrix);
    object[0x24 / 4] = reinterpret_cast<Word>(id); object[0x28 / 4] = reinterpret_cast<Word>(set_id);
    object[0x2c / 4] = reinterpret_cast<Word>(kind);
    parts[0x0c / 4] = reinterpret_cast<Word>(read_part); parts[0x2c / 4] = reinterpret_cast<Word>(part_kind);
    motion[0x34 / 4] = reinterpret_cast<Word>(read_motion);
    Parts negative{parts.data(), 3, bits(-1)};
    Motion moving{motion.data(), {bits(2), bits(4), bits(.5f)}};
    Object target{object.data(), 0, 3, {}, nullptr, &moving};
    target.matrix[3] = bits(3); target.matrix[7] = bits(-4); target.matrix[11] = bits(2);
    Object owner{object.data(), 0x13000006, 3, {}, nullptr, nullptr};
    if (!reg(queue, &target, 0, nullptr, nullptr, 0) || lookup(queue, target.id) != &target) return 3;
    const auto* mesh_vtable = reinterpret_cast<const Word*>(reinterpret_cast<Word>(mesh) + 0x2057c);
    if (mesh_vtable[0x10 / 4] != reinterpret_cast<Word>(mesh) + 0x5320) return 3;
    const auto update = reinterpret_cast<Update>(reinterpret_cast<Word>(control) + 0x27470);
    const auto construct = reinterpret_cast<ConstructWeapon>(reinterpret_cast<Word>(control) + 0x294c0);
    auto& scratch = *reinterpret_cast<Word*>(reinterpret_cast<Word>(ngi) + 0x3722c);
    auto& errno_cell = *reinterpret_cast<Word*>(reinterpret_cast<Word>(control) + 0x4957c);
    for (;;) {
        Input in;
        const size_t size = std::fread(in.data(), 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) break;
        Output out{};
        if (size != sizeof(in) || !run(in, out, update, construct, mesh_vtable, queue, lookup,
                                      owner, target, negative, scratch, errno_cell)) {
            std::fprintf(stderr, "invalid timeline-tail packet or native state\n"); return 4;
        }
        if (std::fwrite(out.data(), 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
    FreeLibrary(mesh); FreeLibrary(control);
    return std::fflush(stdout) == 0 ? 0 : 6;
}
