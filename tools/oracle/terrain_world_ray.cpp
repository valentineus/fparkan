// Native x86 Terrain world-ray traversal with bounded, mutable scene interfaces.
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
    W eax, hit[9], status, tags;
    B registers[80];
    W count, events[64][4];
};
struct FpuImage { W control, status, tags, pointers[4]; B registers[80]; };
static_assert(sizeof(void*) == 4 && sizeof(Reply) == 1156 && sizeof(FpuImage) == 108);

struct Fixture;
struct Node { W* table; Fixture* owner; W id, cls; Node* children[2]; };
struct Queue { W* table; Fixture* owner; };
struct Fixture { W scenario; Reply* reply; Node nodes[5]; Queue queue; W world[3]; };

static W scene_table[16], queue_table[13];
static const W origin[3] = {0x43d10d35, 0x44335bb6, 0x42bd0506};
static const W filter_tail[7] = {0x11223344, 0x55667788, 0x12345678, 0x87654321, 9, 10, 11};

static W pointer(const void* p) { return reinterpret_cast<W>(p); }
static void check_at(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "terrain ray fixture check failed at line %d\n", line); std::abort(); }
}
#define check(ok) check_at((ok), __LINE__)
static bool bit(const Fixture* f, unsigned b) { return (f->scenario & (1u << b)) != 0; }
static void event(Fixture* f, W code, W id, W a, W b) {
    Reply* r = f->reply;
    check(r->count < 64);
    W* e = r->events[r->count++];
    e[0] = code; e[1] = id; e[2] = a; e[3] = b;
}
static void check_inputs(Fixture* f, const W* p, const W* filter) {
    check(std::memcmp(p, origin, sizeof(origin)) == 0);
    check(filter[0] == (bit(f, 1) ? 0x800eu : 0x800fu));
    check(std::memcmp(filter + 1, filter_tail, sizeof(filter_tail)) == 0);
}
static Node* __stdcall first(Queue* q) {
    Fixture* f = q->owner;
    event(f, 1, 0, 0x55, 0);
    return bit(f, 0) ? nullptr : &f->nodes[0];
}
static W __fastcall scene_class(Node* n, W) {
    event(n->owner, 2, n->id, n->cls, 0);
    return n->cls;
}
static W __fastcall query(Node* n, W iid, Node** out) {
    check(iid == 0x18 && *out == nullptr);
    Fixture* f = n->owner;
    const W result = ((n->id == 0 && bit(f, 2)) || (n->id == 1 && bit(f, 12)))
        ? 0 : 0x80000001;
    event(f, 3, n->id, iid, result);
    if (result) *out = n;
    return result;
}
static W __fastcall trace(Node* n, W mode, const W* p, const W* filter, W* hit) {
    Fixture* f = n->owner;
    check(mode == 0x87654321);
    check_inputs(f, p, filter);
    check(hit[0] == 0 && hit[1] == 0xfffffffe && hit[2] == 0xffffffff
        && hit[3] == 0xffffffff && hit[4] == 0xffffffff);
    const W result = ((n->id == 0 && bit(f, 3)) || (n->id == 2 && bit(f, 13)))
        ? 0 : 0x80000000;
    event(f, 4, n->id, mode, result);
    if (!result) return 0;
    const W roots[8] = {0x3f800000, 0x80000000, 0, 0x7fc12345,
                        0x7f800001, 0xbf800000, 0x7f800000, 0xff800000};
    const W heights[5] = {roots[(f->scenario >> 6) & 7], 0x80000000, 0,
                         bit(f, 11) ? 0x7fc12345u : 0xbf800000u, 0x40000000};
    for (W i = 0; i < 8; ++i) hit[i] = 0xa0000000 | (n->id << 8) | i;
    hit[8] = heights[n->id];
    return result;
}
static W __stdcall children(Node* n, const W* from, const W* to, W zero, Node*** out) {
    Fixture* f = n->owner;
    check(from == to && std::memcmp(from, origin, sizeof(origin)) == 0 && zero == 0
        && reinterpret_cast<void*>(*out) == n);
    if (n->id == 1 && bit(f, 5)) f->nodes[0].children[1] = &f->nodes[4];
    const W count = n->id == 0 ? (bit(f, 4) ? 0xffffffffu : 2u)
                  : (n->id == 1 || n->id == 2 ? 1u : 0u);
    event(f, 5, n->id, count, 0);
    if (count && count != 0xffffffff) *out = n->children;
    return count;
}

static bool run(const B* image, W scenario, Reply& reply) {
    Fixture f{};
    f.scenario = scenario; f.reply = &reply;
    const W classes[5] = {0, 1, 2, 3, 15};
    for (W i = 0; i < 5; ++i) {
        f.nodes[i].table = scene_table; f.nodes[i].owner = &f;
        f.nodes[i].id = i; f.nodes[i].cls = classes[i];
    }
    f.nodes[0].children[0] = &f.nodes[1]; f.nodes[0].children[1] = &f.nodes[2];
    f.nodes[1].children[0] = &f.nodes[3]; f.nodes[2].children[0] = &f.nodes[4];
    f.queue = {queue_table, &f}; f.world[2] = pointer(&f.queue);
    for (W i = 0; i < 9; ++i) reply.hit[i] = 0x90000000 | i;
    const W filter[8] = {bit(&f, 1) ? 0x800eu : 0x800fu, filter_tail[0], filter_tail[1],
        filter_tail[2], filter_tail[3], filter_tail[4], filter_tail[5], filter_tail[6]};
    const W mode = 0x87654321;
    const FpuImage initial = {0x007f, 0x0120, 0xffff, {}, {}};
    FpuImage after{};
    if (bit(&f, 9)) reply.hit[8] = bit(&f, 10) ? 0x80000000 : 0;
    using WorldRay = W(__fastcall*)(W, W, const W*, const W*, W*);
    using SceneRay = W(__fastcall*)(W, W, Node*, W, const W*, const W*, W*);
    const auto world_ray = reinterpret_cast<WorldRay>(image + 0x171d0);
    const auto scene_ray = reinterpret_cast<SceneRay>(image + 0x17210);
    __asm { frstor [initial] }
    W eax;
    if (bit(&f, 9)) eax = scene_ray(pointer(f.world), 0, &f.nodes[0], mode, origin, filter, reply.hit);
    else eax = world_ray(pointer(f.world), mode, origin, filter, reply.hit);
    __asm { fnsave [after] }
    reply.eax = eax; reply.status = after.status & 0xffff; reply.tags = after.tags & 0xffff;
    std::memcpy(reply.registers, after.registers, sizeof(reply.registers));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe, 0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96,
        0xab, 0x46, 0xda, 0x77, 0x99, 0xf2, 0x5a, 0x15, 0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad,
    };
    std::vector<wchar_t> path;
    const HANDLE lock = open_gog_image(argv[1], 499712, sha, path);
    if (!lock) return 3;
    const auto module = reinterpret_cast<const B*>(LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH));
    CloseHandle(lock);
    if (!module) return 4;
    scene_table[0] = pointer((const void*)&query);
    scene_table[0x1c / 4] = pointer((const void*)&trace);
    scene_table[0x2c / 4] = pointer((const void*)&scene_class);
    scene_table[0x3c / 4] = pointer((const void*)&children);
    queue_table[0x30 / 4] = pointer((const void*)&first);
    _setmode(_fileno(stdin), _O_BINARY); _setmode(_fileno(stdout), _O_BINARY);
    for (;;) {
        W scenario;
        const auto count = std::fread(&scenario, 1, sizeof(scenario), stdin);
        if (!count && std::feof(stdin)) return 0;
        if (count != sizeof(scenario) || scenario >= (1u << 14)) return 5;
        Reply reply{};
        if (!run(module, scenario, reply) || std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 6;
    }
}
