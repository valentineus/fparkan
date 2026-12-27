/* Control.dll RVA 0x18800 with controlled mesh, scene and world receivers.
   Packets are mirrored in control/pose/alignment/tests.rs. */
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using W = std::uint32_t;
using Vec = std::array<W, 3>;
using Mat = std::array<W, 16>;
constexpr unsigned Max = 3, Events = 32;
struct Point { W node; Vec position, direction; };
struct Surface { W success; std::array<W, 5> key; Vec normal, point; };
struct Input {
    W count, physical, flags, available;
    Mat root;
    Vec scale;
    std::array<Point, Max> points;
    std::array<Mat, Max> nodes;
    std::array<Surface, Max + 1> surfaces;
    W mxcsr, cell, errno_value;
};
struct Event { W kind, a, b; std::array<W, 16> data; std::array<W, 21> fp; };
struct Output {
    W count;
    std::array<Event, Events> events;
    std::array<Mat, 3> pose;
    W mxcsr, cell, errno_value;
    std::array<W, 21> fp;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Point) == 7 * 4 && sizeof(Surface) == 12 * 4);
static_assert(sizeof(Event) == 40 * 4);
struct Fixture {
    const W* table;
    const Input* input;
    Output* output;
    W query;
    bool valid;
};
template<class T> void put(BYTE* p, unsigned off, const T& x) {
    std::memcpy(p + off, &x, sizeof(x));
}
template<class T> T get(const BYTE* p, unsigned off) {
    T x; std::memcpy(&x, p + off, sizeof(x)); return x;
}
void fp_capture(std::array<W, 21>& out) {
    alignas(16) BYTE state[108];
    __asm { fnsave state }
    __asm { frstor state }
    W sw, tw;
    std::memcpy(&sw, state + 4, 4);
    std::memcpy(&tw, state + 8, 4);
    out[0] = (sw & 0xffffu) | (tw << 16);
    std::memcpy(out.data() + 1, state + 28, 80);
}
Event* event(Fixture* f, W kind, W a, W b) {
    if (f->output->count >= Events) { f->valid = false; return nullptr; }
    auto& e = f->output->events[f->output->count++];
    e.kind = kind; e.a = a; e.b = b;
    fp_capture(e.fp);
    return &e;
}
W __stdcall root_matrix(Fixture* f, W selector, const Mat** out) {
    event(f, 1, selector, 0);
    if (selector != 2 || !out) { f->valid = false; return 0; }
    *out = &f->input->root; return 1;
}
W __stdcall node_matrix(Fixture* f, W node, W selector, const Mat** out) {
    event(f, 2, node, selector);
    if (node >= Max || selector != 0 || !out) { f->valid = false; return 0; }
    *out = &f->input->nodes[node]; return 1;
}
W __stdcall publish(Fixture* f, W selector, const Mat* matrix) {
    auto* e = event(f, 6, selector, 0);
    if (selector != 2 || !matrix || !e) { f->valid = false; return 0; }
    e->data = *matrix; return 1;
}
W __stdcall available(Fixture* f) {
    event(f, 7, 0, 0); return f->input->available;
}
W __fastcall world_query(Fixture* f, W selector, const Vec* p, W zero, W*, W* reply) {
    auto* e = event(f, 3, selector, zero);
    if (!e || !p || !reply || (selector != 6 && selector != 10) || zero) {
        f->valid = false; return 0;
    }
    std::memcpy(e->data.data(), p, sizeof(Vec));
    if (selector == 10) return 0;
    const auto index = f->query++;
    if (index > Max) { f->valid = false; return 0; }
    const auto& s = f->input->surfaces[index];
    if (!s.success) return 0;
    std::memcpy(reply, s.key.data(), 5 * 4);
    std::memcpy(reply + 5, s.point.data(), 3 * 4);
    reply[8] = 0;
    return 1;
}
W __stdcall scene_extent(Fixture* f, W mode, W* extent) {
    event(f, 4, mode, 0);
    if (mode != 2 || !extent) { f->valid = false; return 0; }
    extent[3] = 0x7f800000u; return 1;
}
const BYTE* __fastcall surface(Fixture* f, const W* key, W selector) {
    auto* e = event(f, 5, selector, 0);
    if (!e || !key || selector != 3 || !key[0] || key[0] > Max + 1) {
        f->valid = false; return nullptr;
    }
    std::memcpy(e->data.data(), key, 5 * 4);
    const auto& s = f->input->surfaces[key[0] - 1];
    static BYTE result[0x58];
    std::memset(result, 0, sizeof(result));
    put(result, 8, s.normal.data());
    put(result, 0x54, s.point.data());
    return result;
}
void __fastcall notify(Fixture* f, void*, const W* key) {
    auto* e = event(f, 8, 0, 0);
    if (!e || !key) { f->valid = false; return; }
    std::memcpy(e->data.data(), key, 5 * 4);
}

bool run(const BYTE* control, const BYTE* ngi, const Input& in, Output& out) {
    if (in.count > Max || in.physical > 1 || in.available > 1 ||
        (in.mxcsr & ~0x3fu) != 0x1f80) return false;
    std::array<W, 12> mesh_table{};
    std::array<W, 11> node_table{}, world_table{};
    std::array<W, 10> scene_table{};
    mesh_table[0x20/4] = reinterpret_cast<W>(&root_matrix);
    mesh_table[0x1c/4] = reinterpret_cast<W>(&publish);
    mesh_table[0x0c/4] = reinterpret_cast<W>(&available);
    node_table[0x10/4] = reinterpret_cast<W>(&node_matrix);
    world_table[0x28/4] = reinterpret_cast<W>(&world_query);
    world_table[0x18/4] = reinterpret_cast<W>(&surface);
    world_table[0x2c/4] = reinterpret_cast<W>(&notify);
    scene_table[0x24/4] = reinterpret_cast<W>(&scene_extent);
    Fixture mesh{mesh_table.data(), &in, &out, 0, true};
    Fixture nodes{node_table.data(), &in, &out, 0, true};
    Fixture world{world_table.data(), &in, &out, 0, true};
    Fixture scene{scene_table.data(), &in, &out, 0, true};
    std::array<BYTE, 0x670> owner{};
    std::array<BYTE, 0xa0> group{};
    std::array<std::array<W, 9>, Max> points{};
    std::array<std::array<W, 3>, Max> links{};
    std::array<std::array<W, 4>, Max> members{};
    for (unsigned i = 0; i < Max; ++i) {
        points[i][2] = in.points[i].node;
        std::memcpy(points[i].data() + 3, in.points[i].position.data(), 12);
        std::memcpy(points[i].data() + 6, in.points[i].direction.data(), 12);
        links[i][0] = reinterpret_cast<W>(points[i].data());
        links[i][2] = in.points[i].node;
        members[i][0] = i;
    }
    put(owner.data(), 0x1c, &mesh);
    put(owner.data(), 0x20, &nodes);
    put(owner.data(), 0x24, &scene);
    put(owner.data(), 0x44, &world);
    put(owner.data(), 0x58, links.data());
    put(owner.data(), 0x5c, W{Max});
    put(owner.data(), 0x38c, in.count);
    put(owner.data(), 0x394, in.physical);
    put(owner.data(), 0x39c, group.data());
    put(group.data(), 4, in.flags);
    put(group.data(), 0x9c, members.data());
    put(owner.data(), 0x3ac + 4, in.flags);
    put(owner.data(), 0x3ac + 0x9c, members.data());
    put(owner.data(), 0x53c, in.scale);
    *reinterpret_cast<W*>(const_cast<BYTE*>(ngi) + 0x3722c) = in.cell;
    *reinterpret_cast<W*>(const_cast<BYTE*>(control) + 0x4957c) = in.errno_value;
    alignas(16) BYTE saved[512], initial[108]{}, final_state[108];
    const W cw = 0x007f, tags = 0xffff;
    std::memcpy(initial, &cw, 4); std::memcpy(initial + 8, &tags, 4);
    const auto entry = control + 0x18800;
    auto* self = owner.data();
    const W csr = in.mxcsr;
    W final_csr = 0;
    __asm {
        fxsave saved
        frstor initial
        ldmxcsr csr
        mov ecx, self
        mov eax, entry
        call eax
        stmxcsr final_csr
        fnsave final_state
        fxrstor saved
    }
    out.mxcsr = final_csr;
    W sw, tw;
    std::memcpy(&sw, final_state + 4, 4);
    std::memcpy(&tw, final_state + 8, 4);
    out.fp[0] = (sw & 0xffffu) | (tw << 16);
    std::memcpy(out.fp.data() + 1, final_state + 28, 80);
    out.cell = *reinterpret_cast<const W*>(ngi + 0x3722c);
    out.errno_value = *reinterpret_cast<const W*>(control + 0x4957c);
    out.pose[0] = get<Mat>(owner.data(), 0x264);
    out.pose[1] = get<Mat>(owner.data(), 0x2a4);
    out.pose[2] = get<Mat>(owner.data(), 0x2e4);
    return mesh.valid && nodes.valid && world.valid && scene.valid;
}
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto control = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control || !ngi) return 3;
    const auto fast = get<const BYTE*>(control, 0x3b0a8);
    constexpr struct { unsigned slot, rva; } slots[] = {
        {0x10,0x1c540}, {0x18,0x23fc0}, {0x34,0x1d7b0}, {0x38,0x1d830},
        {0x84,0x1cef0}, {0x8c,0x1ca00}, {0x98,0x1df50}
    };
    if (!fast) return 4;
    for (auto s : slots) if (get<const BYTE*>(fast, s.slot) != ngi + s.rva) return 4;
    // These constants are initialized by Control's normal startup routines.
    reinterpret_cast<void (__cdecl*)()>(const_cast<BYTE*>(control) + 0x19a70)();
    reinterpret_cast<void (__cdecl*)()>(const_cast<BYTE*>(control) + 0x19bf0)();
    reinterpret_cast<void (__cdecl*)()>(const_cast<BYTE*>(control) + 0x19d90)();
    reinterpret_cast<void (__cdecl*)()>(const_cast<BYTE*>(control) + 0x19db0)();
    for (;;) {
        Input in;
        const auto n = std::fread(&in, 1, sizeof(in), stdin);
        if (!n && std::feof(stdin)) break;
        Output out{};
        if (n != sizeof(in) || !run(control, ngi, in, out)) return 5;
        if (std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}
