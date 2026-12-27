// AniMesh.dll 0x17580/0x17680. The scene virtual methods and CRT calls
// are controlled. The original list operations and byte movement execute.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using Request = std::array<W, 6>;
constexpr W Base = 0x20000, Parent = Base + 0x100, Child = Base + 0x400;
constexpr W ParentTable = Base + 0x700, ChildTable = Base + 0x780;
constexpr W List = Base + 0x800, Allocation = Base + 0x900;
constexpr W ArenaWords = 1024, EventWords = 8, MaxEvents = 16;
using Reply = std::array<W, 2 + EventWords * MaxEvents + ArenaWords>;
static W* arena;
static Request input;
static W events[MaxEvents][EventWords], event_count, allocations, queries;
static BYTE* image;

static W& field(W address) { return arena[(address - Base) / 4]; }
static void event(std::array<W, EventWords> row) {
    if (event_count >= MaxEvents) std::abort();
    std::memcpy(events[event_count++], row.data(), sizeof(row));
}
static W __stdcall parent(W self) {
    if (self != Child) std::abort();
    return field(Child + 8);
}
static W __fastcall query(W self, W id, W* out) {
    if (self != Parent || id != 6) std::abort();
    event({1, self, id, *out, field(Parent + 0x14), field(Child + 8), 0, 0});
    const W n = ++queries;
    if (!(input[5] & (n == 1 ? 4u : 8u))) *out = Parent;
    return (input[5] & (n == 1 ? 1u : 2u)) ? 0 : 0x80000001u;
}
static W __stdcall set_parent(W self, W to, W joint) {
    if (self != Child) std::abort();
    event({2, self, to, joint, field(Child + 8), field(Child + 0xc), 0, 0});
    field(Child + 8) = to;
    field(Child + 0xc) = joint;
    return 0x12345678;
}
static W __stdcall notify(W self, W other, W kind) {
    if ((self != Parent && self != Child) || (other != Parent && other != Child)) std::abort();
    event({3, self, other, kind, field(Parent + 0x14), field(Child + 8),
           field(Child + 0xc), field(Child + 0x128)});
    return 0x68001000u | kind;
}
static W __stdcall dirty(W self) {
    if (self != Child) std::abort();
    event({4, self, 0, 0, 0, 0, 0, 0});
    field(Child + 0x11c) = 1;
    return 1;
}
static void* __cdecl allocate(W bytes) {
    const W address = Allocation + 0x80 * allocations++;
    event({5, bytes, address, 0, 0, 0, 0, 0});
    return reinterpret_cast<void*>(address);
}
static void __cdecl release(void* address) {
    event({6, reinterpret_cast<W>(address), field(Parent + 0x10),
           field(Parent + 0x14), field(Parent + 0x18), 0, 0, 0});
}
static W __stdcall report(const char* message) {
    const W site = reinterpret_cast<W>(message) - reinterpret_cast<W>(image);
    if (site != 0x22690 && site != 0x22638 && site != 0x22730 && site != 0x226d8)
        std::abort();
    event({7, site, 0, 0, 0, 0, 0, 0});
    return 0x68000000u | site;
}
static void hook(W site, W original, W replacement) {
    BYTE* at = image + site;
    W displacement;
    std::memcpy(&displacement, at + 1, 4);
    if (*at != 0xe8 || reinterpret_cast<W>(at + 5) + displacement != reinterpret_cast<W>(image + original))
        std::abort();
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) std::abort();
    displacement = replacement - reinterpret_cast<W>(at + 5);
    std::memcpy(at + 1, &displacement, 4);
    if (!FlushInstructionCache(GetCurrentProcess(), at, 5) ||
        !VirtualProtect(at, 5, protection, &ignored)) std::abort();
}
static Reply run() {
    if (input[0] > 1 || input[1] > 10 || input[2] < input[1] || input[2] > 10 ||
        input[3] > 11 || input[5] > 31) std::abort();
    for (W i = 0; i < ArenaWords; ++i) arena[i] = 0xbaad0000u + i;
    field(Parent) = ParentTable; field(Child) = ChildTable;
    field(Parent + 0x10) = (input[4] & 4) ? 0 : List;
    field(Parent + 0x14) = input[1]; field(Parent + 0x18) = input[2];
    field(Child + 8) = (input[5] & 16) ? 0x44339900 : input[0] ? Parent : 0;
    field(Child + 0xc) = 0x77123456; field(Child + 0x128) = 0x66774422;
    field(Child + 0x12c) = 0x8899aabb; field(Child + 0x11c) = 0;
    for (W i = 0; i < 10; ++i) field(List + 4 * i) = (i == input[3] ||
        ((input[4] & 1) && i == input[3] + 1)) && i < input[1] ? Child : 0x12000000u + i;
    field(ParentTable) = reinterpret_cast<W>(&query);
    field(ParentTable + 0x50) = reinterpret_cast<W>(&notify);
    field(ChildTable + 0xc) = reinterpret_cast<W>(&parent);
    field(ChildTable + 8) = reinterpret_cast<W>(&set_parent);
    field(ChildTable + 0x50) = reinterpret_cast<W>(&notify);
    field(ChildTable + 0x30) = reinterpret_cast<W>(&dirty);
    event_count = allocations = queries = 0;
    std::memset(events, 0, sizeof(events));
    W entry = reinterpret_cast<W>(image + (input[0] ? 0x17680 : 0x17580));
    W joint = input[4] & 2 ? 0xffffffffu : 0;
    W child = Child, parent_address = Parent;
    W result;
    if (input[0]) {
        __asm {
            push child
            push parent_address
            mov ecx, child
            call dword ptr [entry]
            mov result, eax
        }
    } else {
        __asm {
            push joint
            push child
            push parent_address
            mov ecx, child
            call dword ptr [entry]
            mov result, eax
        }
    }
    Reply reply{};
    reply[0] = result; reply[1] = event_count;
    std::memcpy(reply.data() + 2, events, sizeof(events));
    std::memcpy(reply.data() + 2 + EventWords * MaxEvents, arena, ArenaWords * sizeof(W));
    W* snapshot = reply.data() + 2 + EventWords * MaxEvents;
    const auto normalize = [&](W address, W expected, W marker) {
        if (snapshot[(address - Base) / 4] != expected) std::abort();
        snapshot[(address - Base) / 4] = marker;
    };
    normalize(ParentTable, reinterpret_cast<W>(&query), 0x11110000u);
    normalize(ParentTable + 0x50, reinterpret_cast<W>(&notify), 0x11110050u);
    normalize(ChildTable + 0xc, reinterpret_cast<W>(&parent), 0x2222000cu);
    normalize(ChildTable + 8, reinterpret_cast<W>(&set_parent), 0x22220008u);
    normalize(ChildTable + 0x50, reinterpret_cast<W>(&notify), 0x22220050u);
    normalize(ChildTable + 0x30, reinterpret_cast<W>(&dirty), 0x22220030u);
    return reply;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,
        0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,
        0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    const HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    arena = static_cast<W*>(VirtualAlloc(reinterpret_cast<void*>(Base), ArenaWords * sizeof(W),
        MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (reinterpret_cast<W>(arena) != Base) return 4;
    for (W site : {0x175aau, 0x175c8u, 0x17690u}) hook(site, 0x19466, reinterpret_cast<W>(&allocate));
    hook(0x175ee, 0x1935d, reinterpret_cast<W>(&release));
    for (W site : {0x17596u, 0x17653u, 0x176c0u, 0x176eau}) hook(site, 0x1932a, reinterpret_cast<W>(&report));
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        const auto n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(input)) return 6;
        const Reply reply = run();
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 7;
    }
}
