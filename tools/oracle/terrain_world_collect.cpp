// Native x86 Terrain world sphere enumeration with bounded scene callbacks.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = std::uint8_t;
struct Reply {
    W eax, output_changed, count, capacity, world[37], ids[100], status, tags;
    B registers[80];
    W event_count, events[256][4];
};
struct FpuImage { W control, status, tags, pointers[4]; B registers[80]; };
static_assert(sizeof(void*) == 4 && sizeof(Reply) == 4752 && sizeof(FpuImage) == 108);
struct Fixture;
struct Node { W* table; Fixture* owner; W id, cls; Node* children[53]; };
struct Queue { W* table; Fixture* owner; };
struct Fixture { W scenario; Reply* reply; Node nodes[54]; Queue queue; };
static W scene_table[16], queue_table[13];
static W pointer(const void* p) { return reinterpret_cast<W>(p); }
static void check_at(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "terrain collect fixture failed at %d\n", line); std::abort(); }
}
#define check(x) check_at((x), __LINE__)
static bool bit(const Fixture* f, unsigned n) { return (f->scenario & (1u << n)) != 0; }
static void event(Fixture* f, W code, W id, W a, W b) {
    Reply* r = f->reply;
    check(r->event_count < 256);
    W* e = r->events[r->event_count++];
    e[0] = code; e[1] = id; e[2] = a; e[3] = b;
}
static Node* __stdcall first(Queue* q) {
    event(q->owner, 1, 0, 0x55, 0);
    return bit(q->owner, 7) ? nullptr : &q->owner->nodes[0];
}
static W __fastcall scene_class(Node* n, W) {
    event(n->owner, 2, n->id, n->cls, 0);
    return n->cls;
}
static W __fastcall query(Node* n, W iid, Node** out) {
    check(iid == 0x18);
    const W result = ((n->id == 0 && bit(n->owner, 2)) ||
                      (n->id == 2 && bit(n->owner, 3))) ? 0 : 0x80000001;
    event(n->owner, 3, n->id, iid, result);
    if (result) *out = n;
    return result;
}
static void __stdcall sphere(Node* n, W selector, W* out) {
    check(selector == 2 && out[0] == 0 && out[1] == 0 && out[2] == 0 && out[3] == 0);
    const W shape = bit(n->owner, 6) ? 0 : n->id % 4;
    out[0] = shape == 1 ? 0x40000000 : shape == 2 ? 0x40400000 :
             shape == 3 ? 0x7fc12345 : 0;
    out[3] = 0x3f800000;
    event(n->owner, 4, n->id, selector, out[3]);
}
static W __stdcall children(Node* n, const W* from, const W* to, W radius, Node*** out) {
    Fixture* f = n->owner;
    check(from == to && from[3] == radius);
    if (n->id == 1 && bit(f, 5)) f->nodes[0].children[1] = &f->nodes[3];
    const W count = n->id != 0 ? 0 : bit(f, 4) ? 0xffffffff : bit(f, 6) ? 53 : 3;
    event(f, 5, n->id, count, radius);
    if (count && count != 0xffffffff) *out = n->children;
    return count;
}
static bool run(const B* image, W scenario, Reply& reply) {
    Fixture f{};
    f.scenario = scenario; f.reply = &reply;
    for (W i = 0; i < 54; ++i) {
        f.nodes[i].table = scene_table; f.nodes[i].owner = &f;
        f.nodes[i].id = i; f.nodes[i].cls = i % 16;
        if (i) f.nodes[0].children[i - 1] = &f.nodes[i];
    }
    f.queue = {queue_table, &f};
    W world[0x94 / 4]{};
    world[2] = pointer(&f.queue);
    const W input[4] = {bit(&f, 9) ? 0x3f000001u : 0, bit(&f, 9) ? 0xbf000001u : 0,
                        bit(&f, 9) ? 0x3e800001u : 0, bit(&f, 9) ? 0x3f800001u : 0x3f800000u};
    const W mask = bit(&f, 1) ? 0xaaaa : 0xffff;
    const bool direct = bit(&f, 8);
    world[0x8c / 4] = direct ? 0 : 0x77;
    if (bit(&f, 10)) {
        using Allocate = void*(__cdecl*)(W);
        auto* data = static_cast<Node**>(reinterpret_cast<Allocate>(image + 0x57f14)(0xc8));
        check(data != nullptr);
        for (W i = 0; i < 50; ++i) data[i] = &f.nodes[53];
        world[0x88 / 4] = pointer(data);
        world[0x90 / 4] = 50;
    }
    Node** output = reinterpret_cast<Node**>(0xdeadbeef);
    const FpuImage initial = {0x007f, 0x0120, 0xffff, {}, {}};
    const W seed = 0x3f123456;
    FpuImage after{};
    using Collect = W(__stdcall*)(W*, const W*, const W*, Node***);
    using Traverse = void(__fastcall*)(W*, W, Node*, const W*, const W*, W*);
    __asm { frstor [initial] }
    if (bit(&f, 9)) { __asm { fld dword ptr [seed] } }
    if (direct) {
        reinterpret_cast<Traverse>(image + 0x17340)(world, 0, &f.nodes[0], input, &mask, world + 0x88 / 4);
        reply.eax = 0;
    } else {
        reply.eax = reinterpret_cast<Collect>(image + 0x174b0)(world, input, &mask, &output);
    }
    __asm { fnsave [after] }
    reply.status = after.status & 0xffff; reply.tags = after.tags & 0xffff;
    std::memcpy(reply.registers, after.registers, sizeof(reply.registers));
    reply.output_changed = output != reinterpret_cast<Node**>(0xdeadbeef);
    if (reply.output_changed) check(pointer(output) == world[0x88 / 4]);
    reply.count = world[0x8c / 4]; reply.capacity = world[0x90 / 4];
    std::memcpy(reply.world, world, sizeof(world));
    reply.world[2] = 0x55;
    reply.world[0x88 / 4] = world[0x88 / 4] != 0;
    for (W& id : reply.ids) id = 0xffffffff;
    if (reply.count != 0x77) {
        check(reply.count <= 100);
        auto** data = reinterpret_cast<Node**>(world[0x88 / 4]);
        for (W i = 0; i < reply.count; ++i) reply.ids[i] = data[i]->id;
    }
    if (bit(&f, 10) && reply.capacity == 50) {
        auto** data = reinterpret_cast<Node**>(world[0x88 / 4]);
        for (W i = 0; i < 50; ++i) reply.ids[i] = data[i]->id;
    }
    using Destroy = void(__fastcall*)(W*);
    reinterpret_cast<Destroy>(image + 0x16760)(world);
    return true;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,0x96,
        0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad};
    std::vector<wchar_t> path;
    const HANDLE lock = open_gog_image(argv[1], 499712, sha, path);
    if (!lock) return 3;
    const auto module = reinterpret_cast<const B*>(LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH));
    CloseHandle(lock);
    if (!module) return 4;
    scene_table[0] = pointer((const void*)&query);
    scene_table[0x24 / 4] = pointer((const void*)&sphere);
    scene_table[0x2c / 4] = pointer((const void*)&scene_class);
    scene_table[0x3c / 4] = pointer((const void*)&children);
    queue_table[0x30 / 4] = pointer((const void*)&first);
    _setmode(_fileno(stdin), _O_BINARY); _setmode(_fileno(stdout), _O_BINARY);
    for (;;) {
        W scenario;
        const auto n = std::fread(&scenario, 1, sizeof(scenario), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(scenario) || scenario >= 2048) return 5;
        Reply reply{};
        if (!run(module, scenario, reply) || std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 6;
    }
}
