// Native x86 Terrain landscape ray fixture. The face interface and storage are
// supplied by the fixture; the traversal and arithmetic execute in Terrain.dll.
#include "gog_image.h"
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = std::uint8_t;
struct FpuImage { W control, status, tags, pointers[4]; B registers[80]; };
struct Reply {
    W eax, hit[9], status, tags;
    B registers[80];
    W count, events[16][3];
};
struct Face {
    W* vertices[3];
    W unused0[4];
    W* normal;
    W offset, unused1[6], flags;
};
static_assert(sizeof(void*) == 4 && sizeof(FpuImage) == 108);
static_assert(offsetof(Face, normal) == 0x1c && offsetof(Face, flags) == 0x3c);
static_assert(sizeof(Reply) == 324);

struct Fixture {
    W scenario, mode;
    Reply* reply;
    std::array<W, (0x134 + 0x7b80) / 4> storage;
    W grid[9], nodes[10], slots[0x100 / 4], dynamic[3], list[4];
    W vertex[2][3][3], normal[2][3];
    Face faces[2];
    W owner_table[16], scene_table[16], face_table[16];
};
static Fixture* current;
static const B* module_image;
static W pointer(const void* p) { return reinterpret_cast<W>(p); }
static bool bit(W x, unsigned n) { return (x & (1u << n)) != 0; }
static void check_at(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "landscape height fixture failed at %d\n", line); std::abort(); }
}
#define check(ok) check_at((ok), __LINE__)
static W* object(Fixture& f) { return f.storage.data() + 0x134 / 4; }
static W ordinal(Fixture& f, W p) {
    if (p == pointer(&f.faces[0])) return 0x60000000;
    if (p == pointer(&f.faces[1])) return 0x60000004;
    return p;
}
static void event(W kind, W a, W b) {
    Reply& r = *current->reply;
    check(r.count < 16);
    W* e = r.events[r.count++];
    e[0] = kind; e[1] = a; e[2] = b;
}
static Face* __fastcall lookup(void*, W id, W selector) {
    Fixture& f = *current;
    event(1, ordinal(f, id), selector);
    if (selector == 0x13) {
        check(id < (bit(f.scenario, 19) ? 2u : 1u));
        return bit(f.scenario, 14) ? nullptr : &f.faces[id];
    }
    check(selector == 3 && (id == pointer(&f.faces[1])
        || (bit(f.scenario, 19) && id == pointer(&f.faces[0]))));
    return bit(f.scenario, 15) ? nullptr : reinterpret_cast<Face*>(id);
}
static W __fastcall face_id(void*, W) {
    event(2, 0x19000000, 0);
    return 0x19000000;
}
// Intercept only the original warning logger in this private DLL mapping.
static void __fastcall warning(void*, W context, W message) {
    check(context == pointer(module_image + 0x6b360));
    check(message == pointer(module_image + 0x6b37c));
    event(3, current->mode & ~0xcu, 0);
}
static void install_warning_hook(B* image) {
    B* target = image + 0x4fe60;
    DWORD old_protect, ignored;
    check(VirtualProtect(target, 5, PAGE_EXECUTE_READWRITE, &old_protect) != 0);
    target[0] = 0xe9;
    const W relative = pointer(reinterpret_cast<const void*>(&warning)) - pointer(target + 5);
    std::memcpy(target + 1, &relative, 4);
    check(VirtualProtect(target, 5, old_protect, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), target, 5) != 0);
}
static bool run(const B* image, W scenario, Reply& reply) {
    Fixture f{};
    current = &f;
    f.scenario = scenario;
    const bool tilted = bit(scenario, 18);
    const W axis = tilted ? ((scenario >> 16) & 3) : 2;
    check(axis < 3);
    f.mode = axis | (((scenario >> 10) & 3) << 2);
    f.reply = &reply;
    W* o = object(f);
    f.owner_table[9] = pointer(reinterpret_cast<const void*>(&face_id));
    f.scene_table[7] = pointer(image + 0x14b20);
    f.face_table[4] = pointer(reinterpret_cast<const void*>(&lookup));
    f.storage[0] = pointer(f.owner_table);
    o[0] = pointer(f.scene_table);
    o[1] = pointer(f.face_table);
    o[0x10 / 4] = pointer(f.nodes);
    o[0x14 / 4] = pointer(f.slots);
    o[0x7a28 / 4] = pointer(f.grid);
    o[0x7a2c / 4] = pointer(f.dynamic);
    o[0x7aec / 4] = 1;
    f.grid[1] = f.grid[2] = 0;
    f.grid[3] = f.grid[4] = 0x40000000;
    f.grid[5] = f.grid[6] = 0x3f000000;
    f.grid[7] = f.grid[8] = 1;
    f.nodes[2] = 0;
    f.slots[0x8c / 4] = bit(scenario, 0) ? (bit(scenario, 19) ? 0x00020000u : 0x00010000u) : 0;
    f.dynamic[0] = pointer(f.list);
    f.dynamic[1] = bit(scenario, 1) ? (bit(scenario, 20) ? 0xffffffffu : (bit(scenario, 19) ? 2u : 1u)) : 0;
    f.list[0] = pointer(&f.faces[1]);
    f.list[2] = pointer(&f.faces[0]);
    constexpr W xy[3][2] = {{0, 0}, {0x40000000, 0}, {0, 0x40000000}};
    for (W n = 0; n < 2; ++n) {
        for (W i = 0; i < 3; ++i) {
            const W j = ((n == 0 ? bit(scenario, 4) : bit(scenario, 8)) && i != 0) ? 3 - i : i;
            f.vertex[n][i][0] = xy[j][0];
            f.vertex[n][i][1] = xy[j][1];
            f.vertex[n][i][2] = tilted
                ? (n ? (j ? 0x40000000u : 0x3f800000u) : (j ? 0x3f800000u : 0u))
                : (n ? 0x3f800000u : 0u);
            f.faces[n].vertices[i] = f.vertex[n][i];
        }
        if (tilted) f.normal[n][0] = f.normal[n][1] = 0xbf800000;
        f.normal[n][2] = n || !bit(scenario, 3) ? (tilted ? 0x40000000u : 0x3f800000u) : 0;
        f.faces[n].normal = f.normal[n];
        f.faces[n].offset = n ? (tilted ? 0xc0000000u : 0xbf800000u) : 0;
        f.faces[n].flags = n ? 0x20000 : (bit(scenario, 2) ? 0x2000 : 0x100);
    }
    constexpr W points[8][2] = {
        {0x3f000000, 0x3f000000}, {0, 0}, {0x3f800000, 0x3f800000},
        {0x40000000, 0x40000000}, {0xbf800000, 0x3f000000}, {0x40000000, 0},
        {0x3f000000, 0x3fc00000}, {0x40800000, 0}
    };
    const W p = (scenario >> 5) & 7;
    const W origin[3] = {points[p][0], points[p][1],
        bit(scenario, 9) ? 0xbf800000u : (tilted ? 0x3f000000u : 0x40000000u)};
    W filter[8] = {};
    filter[0] = 0xa;
    if (bit(scenario, 21)) filter[1] = 2;
    if (bit(scenario, 22)) filter[2] = 1;
    if (bit(scenario, 12)) filter[6] = 1;
    if (bit(scenario, 13)) filter[5] = 0x600;
    for (W i = 0; i < 9; ++i) reply.hit[i] = 0xa0000000 | i;
    const FpuImage initial = {0x007f, 0x0120, 0xffff, {}, {}};
    FpuImage after{};
    using Ray = W(__fastcall*)(void*, W, const W*, const W*, W*);
    const auto call = reinterpret_cast<Ray>(image + 0x14b20);
    __asm { frstor [initial] }
    const W eax = call(o, f.mode, origin, filter, reply.hit);
    __asm { fnsave [after] }
    reply.eax = eax;
    if (reply.hit[2] == pointer(&f.faces[0]) || reply.hit[2] == pointer(&f.faces[1]))
        reply.hit[2] = ordinal(f, reply.hit[2]);
    if (reply.hit[4] == pointer(&f.faces[0]) || reply.hit[4] == pointer(&f.faces[1]))
        reply.hit[4] = ordinal(f, reply.hit[4]);
    reply.status = after.status & 0xffff;
    reply.tags = after.tags & 0xffff;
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
    auto image = reinterpret_cast<B*>(LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH));
    CloseHandle(lock);
    if (!image) return 4;
    module_image = image;
    install_warning_hook(image);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    for (;;) {
        W scenario;
        const auto count = std::fread(&scenario, 1, sizeof(scenario), stdin);
        if (!count && std::feof(stdin)) return 0;
        if (count != sizeof(scenario) || scenario >= (1u << 23)) return 5;
        Reply reply{};
        if (!run(image, scenario, reply) || std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 6;
    }
}
