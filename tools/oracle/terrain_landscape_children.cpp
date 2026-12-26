// Terrain.dll RVA 0x12200 point and radius queries. Build x86 /std:c++20 /EHsc /W4 /WX /Od /MT.
// Binary stdin is a scenario DWORD, stdout the normalized result and x87 image.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = unsigned char;
constexpr unsigned Events = 128, Sample = 16, Words = 9 + 2 * Events + Sample + 24 + 15 + 3;
using Reply = std::array<W, Words>;
struct FpuImage { W control, status, tags, pointers[4]; B registers[80]; };
struct Row { W* data; W count, capacity; };
struct Object { W* table; W id; };
static_assert(sizeof(void*) == 4 && sizeof(Row) == 12 && sizeof(FpuImage) == 108);

constexpr std::array<W, 8> Values{
    0xbf800000, 0, 0x3f000000, 0x3f800000, 0x3fc00000, 0x40200000, 0x40600000, 0x40a00000
};
constexpr std::array<W, 8> Floor{0, 0, 0, 1, 1, 2, 3, 5};
constexpr std::array<W, 4> Small{0, 0x3f800000, 0x40000000, 0x40400000};
constexpr std::array<W, 4> Radius{0, 0x3f800000, 0x40000000, 0x41200000};
constexpr std::array<W, 4> Capacity{0, 1, 3, 100};
constexpr std::array<W, 8> Radii{
    0x3e800000, 0x3f000000, 0x3f800000, 0x3fc00000,
    0x40000000, 0xbe800000, 0xbf800000, 0xc0000000
};
constexpr std::array<W, 8> ZValues{
    0, 0x3f000000, 0x3f800000, 0x40000000,
    0xbf800000, 0x40400000, 0x7fc12345, 0x7f800000
};
constexpr std::array<int, 8> ValueQuarters{-4, 0, 2, 4, 6, 10, 14, 20};
constexpr std::array<int, 8> RadiusQuarters{1, 2, 4, 6, 8, -1, -4, -8};
constexpr W Spheres[4][4] = {
    {0, 0, 0, 0}, {0x3f800000, 0x3f800000, 0x3f800000, 0x3f000000},
    {0x40000000, 0x3f800000, 0, 0x3f800000},
    {0x40400000, 0x40400000, 0x40000000, 0x3fc00000}
};
constexpr W MatrixPos[4][3] = {
    {0, 0, 0}, {0x3f800000, 0x40000000, 0},
    {0x40000000, 0x3f800000, 0x3f800000}, {0x40400000, 0x40400000, 0x40000000}
};

using Allocate = void* (__cdecl*)(W);
using Release = void (__cdecl*)(void*);
using Children = W (__stdcall*)(void*, const W*, W**);

struct Fixture {
    alignas(16) std::array<W, 0x7c18 / 4> land{};
    std::array<W, 9> grid{};
    std::array<Row, 12> a{}, b{};
    std::array<std::array<W, 8>, 12> da{}, db{};
    std::array<W, 9> query_table{};
    std::array<W, 10> sphere_table{};
    std::array<W, 7> scene_table{};
    std::array<Object, 4> children{}, secondary{};
    std::array<std::array<W, 12>, 4> matrices{};
    std::array<W, 7> point{};
    std::array<std::array<W, 2>, Events> events{};
    W seed{}, script{}, cell{}, queries{}, spheres{}, event_count{}, cap{}, present{}, depth{};
    W nested_result = 0xffffffff;
    bool radius{}, secondary_seen[2]{}, matrix_seen[2]{}, nested_output_matches{};
    W* initial{};
    W* out = reinterpret_cast<W*>(0x1234);
    Allocate allocate{};
    Release release{};
    Children call{};

    W& field(W offset) { return land[offset / 4]; }
    void event(W kind, W id) {
        if (event_count >= Events) std::abort();
        events[event_count++] = {kind, id};
    }
    void init(W s, bool r) {
        seed = s; radius = r; script = r ? s >> 12 : s;
        const W x = s % 8, y = (s / 8) % 8;
        cell = (Floor[x] < 3 ? Floor[x] : 2) * 4 + (Floor[y] < 4 ? Floor[y] : 3);
        point = {Values[x], Values[y], 0, s % 13 == 0 ? 0x42c60000u : Values[x], Values[y], 0,
                 s % 3 == 0 ? 0x80000000u : s % 3 == 1 ? 0u : 0x7fc12345u};
        if (radius) {
            W z = ZValues[(s >> 6) & 7];
            if (z == 0x7f800000 && (script & 1)) z |= 0x80000000;
            point = {Values[x], Values[y], z, Values[x], Values[y], z, Radii[(s >> 9) & 7]};
        }
        grid = {0, 0, 0, 0, 0, 0x3f800000, 0x3f800000, 3, 4};
        query_table[0] = reinterpret_cast<W>(&query);
        query_table[8] = reinterpret_cast<W>(&matrix);
        sphere_table[9] = reinterpret_cast<W>(&sphere);
        scene_table[6] = reinterpret_cast<W>(&scene);
        field(4) = reinterpret_cast<W>(scene_table.data());
        for (W id = 0; id < 4; ++id) {
            children[id] = {query_table.data(), id};
            secondary[id] = {sphere_table.data(), id};
            for (W axis = 0; axis < 3; ++axis) matrices[id][3 + axis * 4] = MatrixPos[id][axis];
        }
        for (W row = 0; row < 12; ++row) {
            const W count = radius ? (script + row * 2) % 3 : (s + row * 3) % 6;
            a[row] = {da[row].data(), count, 8};
            b[row] = {db[row].data(), (count + 1) % (radius ? 3u : 6u), 8};
            for (W j = 0; j < 8; ++j) {
                da[row][j] = reinterpret_cast<W>(&children[(s / 3 + row + j * 2) % 4]);
                db[row][j] = reinterpret_cast<W>(&children[(s / 3 + row + j * 2 + 1) % 4]);
            }
        }
        field(0x7b60) = reinterpret_cast<W>(grid.data());
        field(0x7b70) = reinterpret_cast<W>(a.data());
        field(0x7c10) = 2;
        cap = Capacity[script % 4];
        present = script % 5 != 0;
        field(0x7c14) = cap;
        if (present) {
            initial = static_cast<W*>(allocate((cap ? cap : 1) * 4));
            if (!initial) std::abort();
            for (W i = 0; i < (cap ? cap : 1); ++i) initial[i] = 0xabcdef01;
            field(0x7c0c) = reinterpret_cast<W>(initial);
        }
    }

    static Fixture* active;
    static W __fastcall query(void* self, W iid, void** out) {
        auto& f = *active;
        const auto* object = static_cast<Object*>(self);
        const W id = object->id;
        if (iid != 0x18 || id >= 4) std::abort();
        f.event(1, id);
        ++f.queries;
        if (f.radius) {
            if (f.queries == 1) {
                if (f.script % 4 == 0) {
                    f.field(0x7b70) = reinterpret_cast<W>(f.b.data());
                    for (auto& row : f.da) row[0] = reinterpret_cast<W>(&f.children[(id + 1) % 4]);
                }
                if (f.script % 7 == 0) f.grid[8] = 3;
                if (f.script % 17 == 0) {
                    ++f.depth;
                    f.nested_result = f.call(reinterpret_cast<B*>(f.land.data()) + 0x138,
                                             f.point.data(), &f.out);
                    --f.depth;
                    f.nested_output_matches = f.out == reinterpret_cast<W*>(f.field(0x7c0c));
                }
            }
            if ((f.script + id * 3) % 5 == 0) return 0;
            if (!f.secondary_seen[f.depth] || f.script % 7 != 0) {
                *out = &f.secondary[id];
                f.secondary_seen[f.depth] = true;
            }
            return 1;
        }
        if (f.queries == 1 && f.seed % 4 == 0)
            f.a[f.cell].count = (f.a[f.cell].count + 2) % 6;
        if ((f.seed + id * 3) % 5 == 0) return 0;
        *out = &f.secondary[id];
        return 1;
    }
    static W __stdcall sphere(void* self, W mode, W* out) {
        auto& f = *active;
        const W id = static_cast<Object*>(self)->id;
        if (mode != 2 || id >= 4) std::abort();
        f.event(2, id);
        ++f.spheres;
        if (f.radius) {
            if ((f.script + id) % 7 == 0) return 0;
            std::memcpy(out, Spheres[id], 16);
            if (f.script % 11 == 0 && id == 2) out[2] = 0x7fc12345;
            if (f.script % 13 == 0 && id == 3) out[3] = 0xbf800000;
            return f.script ^ id;
        }
        if (f.spheres == 1 && f.seed % 3 == 0)
            f.field(0x7b70) = reinterpret_cast<W>(f.b.data());
        if ((f.seed + id) % 7 == 0) return 0;
        out[0] = Small[id]; out[1] = Small[id]; out[2] = 0x7fc12345;
        out[3] = Radius[(f.seed + id) % 4];
        return f.seed ^ id;
    }
    static W __stdcall scene(void* self, W** out) {
        auto& f = *active;
        if (self != &f.field(4)) std::abort();
        f.event(3, 0);
        *out = reinterpret_cast<W*>(0x70000);
        return 0x12345678;
    }
    static W __stdcall matrix(void* self, W selector, W** out) {
        auto& f = *active;
        const W id = static_cast<Object*>(self)->id;
        if (selector != 0 || id >= 4) std::abort();
        f.event(4, id);
        if (!f.matrix_seen[f.depth]) {
            const int q = ValueQuarters[(f.seed >> 3) & 7] + RadiusQuarters[(f.seed >> 9) & 7];
            const int floor = q < 0 ? (q - 3) / 4 : q / 4;
            if (reinterpret_cast<W>(*out) != static_cast<W>(floor)) std::abort();
        }
        if (!f.matrix_seen[f.depth] || f.script % 5 != 0) {
            *out = f.matrices[id].data();
            f.matrix_seen[f.depth] = true;
        }
        return 0x87654321u ^ f.script;
    }
};
Fixture* Fixture::active = nullptr;

static void run(const B* base, W packet, Reply& reply, B* registers) {
    const bool radius = (packet & 0x80000000u) != 0;
    const W seed = packet & 0x7fffffffu;
    Fixture f{};
    f.allocate = reinterpret_cast<Allocate>(const_cast<B*>(base + 0x57f14));
    f.release = reinterpret_cast<Release>(const_cast<B*>(base + 0x579c0));
    f.init(seed, radius);
    FpuImage start{0x007f, 0, 0xffff, {}, {}}, saved{}, finish{};
    f.call = reinterpret_cast<Children>(const_cast<B*>(base + 0x12200));
    Fixture::active = &f;
    W result;
    __asm { fnsave [saved] }
    __asm { frstor [start] }
    result = f.call(reinterpret_cast<B*>(f.land.data()) + 0x138, f.point.data(), &f.out);
    __asm { fnsave [finish] }
    __asm { frstor [saved] }
    Fixture::active = nullptr;

    auto* list = reinterpret_cast<W*>(f.field(0x7c0c));
    const W count = f.field(0x7c10);
    reply.fill(0);
    reply[0] = result; reply[1] = count; reply[2] = f.field(0x7c14);
    reply[3] = !list ? 0 : list == f.initial ? 1 : 2;
    reply[4] = f.out == reinterpret_cast<W*>(0x1234) ? 3 :
        f.out == reinterpret_cast<W*>(0x70000) ? 2 : !f.out ? 0 : f.out == list ? 1 : 4;
    reply[5] = f.field(0x7b70) == reinterpret_cast<W>(f.b.data());
    reply[6] = f.queries; reply[7] = f.spheres; reply[8] = f.event_count;
    for (W i = 0; i < f.event_count; ++i) {
        reply[9 + 2 * i] = f.events[i][0]; reply[10 + 2 * i] = f.events[i][1];
    }
    const W initial = f.present ? f.cap : 0;
    const W valid = !list ? 0 : !radius && seed % 13 == 0 ? initial : initial > count ? initial : count;
    for (W i = 0; i < Sample && i < valid; ++i) {
        W value = list[i];
        for (W id = 0; id < 4; ++id)
            if (value == reinterpret_cast<W>(&f.children[id])) value = 0x90000000u | id;
        reply[9 + 2 * Events + i] = value;
    }
    for (W i = 0; i < 12; ++i) {
        reply[9 + 2 * Events + Sample + 2 * i] = f.a[i].count;
        reply[10 + 2 * Events + Sample + 2 * i] = f.b[i].count;
    }
    const unsigned extra = 9 + 2 * Events + Sample + 24;
    reply[extra] = f.grid[8];
    for (W row = 0; row < 12; ++row) {
        W id = 4;
        for (W i = 0; i < 4; ++i)
            if (f.da[row][0] == reinterpret_cast<W>(&f.children[i])) id = i;
        if (id == 4) std::abort();
        reply[extra + 1 + row] = id;
    }
    reply[extra + 13] = f.nested_result;
    reply[extra + 14] = f.nested_output_matches;
    reply[Words - 3] = 0; // errno remains unchanged for these finite grid coordinates
    reply[Words - 2] = finish.status & 0xffff;
    reply[Words - 1] = finish.tags & 0xffff;
    std::memcpy(registers, finish.registers, 80);
    if (list) f.release(list);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto* base = reinterpret_cast<const B*>(load_gog_camera_image(argv[1], GogCameraImage::terrain));
    if (!base) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        W seed;
        const auto size = std::fread(&seed, 1, sizeof(seed), stdin);
        if (!size && std::feof(stdin)) return 0;
        if (size != sizeof(seed)) return 5;
        Reply reply; B registers[80];
        run(base, seed, reply, registers);
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply) ||
            std::fwrite(registers, 1, sizeof(registers), stdout) != sizeof(registers)) return 6;
    }
}
