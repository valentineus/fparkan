// x86 AniMesh.dll +0x1190. The native destructors run with controlled child,
// manager and operator-delete callbacks. The packet includes every owner word.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned words = 0x7bc / 4;
constexpr Word scene_id = 0x60000000, children_id = 0x61000000,
    alternate_id = 0x61000100, names_id = 0x62000000, manager_id = 0x63000000,
    child_id = 0x64000000, other_child_id = 0x65000000;
constexpr Word slots[] = {0x17c, 0x180, 0x178, 0x158, 0x15c, 0x14c, 0x140,
    0x174, 0x150, 0x154, 0x184, 0x16c, 0x170, 0x6f4};
struct Request { Word mask, count, nulls, flags, mutation, seed; };
struct Reply { Word result, count, events[24][4], scene[words]; };
struct Manager { Word* table; };
static_assert(sizeof(Request) == 24 && sizeof(Reply) == (2 + 24 * 4 + words) * 4);

static Request input;
static Reply output;
static Word scene[words], children[4], alternate[4], manager_table[2];
static Manager managers[14];
static BYTE* image;
static bool valid, child_changed, manager_changed;

static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word table_id(Word p) {
    if (p == address(image + 0x201d4)) return 0x100201d4;
    if (p == address(image + 0x201cc)) return 0x100201cc;
    if (p == address(image + 0x201c0)) return 0x100201c0;
    if (p == address(image + 0x20230)) return 0x10020230;
    if (p == address(image + 0x20d28)) return 0x10020d28;
    return p;
}
static Word object_id(Word p) {
    if (p == address(scene)) return scene_id;
    if (p == address(children)) return children_id;
    if (p == address(alternate)) return alternate_id;
    for (unsigned i = 0; i < 14; ++i)
        if (p == address(&managers[i])) return manager_id + (i + 1) * 4;
    return p;
}
static void event(Word kind, Word object, Word arg, Word extra) {
    if (output.count == 24) { valid = false; return; }
    Word* e = output.events[output.count++];
    e[0] = kind; e[1] = object; e[2] = arg; e[3] = extra;
}
static void __stdcall delete_child(Word child, Word flags) {
    event(1, child, flags, table_id(scene[0]));
    if (!child_changed && (input.mutation & 1)) {
        child_changed = true;
        scene[0x10 / 4] = address(alternate);
        scene[0x14 / 4] = 0;
    }
}
static void __fastcall delete_manager(Manager* self, void*) {
    const Word id = object_id(address(self));
    if (id < manager_id + 4 || id > manager_id + 14 * 4) { valid = false; return; }
    event(2, id, 4, table_id(scene[0]));
    if (!manager_changed) {
        manager_changed = true;
        if (input.mutation & 2) scene[0x180 / 4] = 0;
        if (input.mutation & 4) scene[0x6e4 / 4] = 0;
        if (input.mutation & 8) scene[0x10 / 4] = address(alternate);
    }
}
static void __cdecl delete_allocation(Word p) {
    event(3, object_id(p), table_id(scene[0x6e0 / 4]), table_id(scene[0]));
}
static bool patch_jump(BYTE* at, const void* target) {
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    const Word relative = address(target) - address(at + 5);
    at[0] = 0xe9;
    std::memcpy(at + 1, &relative, 4);
    FlushInstructionCache(GetCurrentProcess(), at, 5);
    return VirtualProtect(at, 5, protection, &ignored) != 0;
}
static bool run() {
    if (input.count != 0xffffffff && input.count > 4) return false;
    std::memset(&output, 0, sizeof(output));
    for (unsigned i = 0; i < words; ++i)
        scene[i] = (input.seed + i * 73) ^ (i >> 3);
    for (unsigned i = 0; i < 4; ++i) {
        children[i] = input.nulls & (1 << i) ? 0 : child_id + i * 4;
        alternate[i] = input.nulls & (1 << i) ? 0 : other_child_id + i * 4;
    }
    scene[0x10 / 4] = static_cast<std::int32_t>(input.count) > 0 || (input.seed & 1)
        ? address(children) : 0;
    scene[0x14 / 4] = input.count;
    scene[0x6e0 / 4] = 0xdead6e00;
    scene[0x6e4 / 4] = input.seed & 2 ? names_id : 0;
    for (unsigned i = 0; i < 14; ++i) {
        managers[i].table = manager_table;
        scene[slots[i] / 4] = input.mask & (1 << i) ? address(&managers[i]) : 0;
    }
    valid = true;
    child_changed = manager_changed = false;
    using Destroy = Word (__thiscall *)(Word*, Word);
    const Word result = reinterpret_cast<Destroy>(image + 0x1190)(scene, input.flags);
    if (!valid || result != address(scene)) return false;
    output.result = scene_id;
    std::memcpy(output.scene, scene, sizeof(scene));
    output.scene[0] = table_id(output.scene[0]);
    output.scene[0x130 / 4] = table_id(output.scene[0x130 / 4]);
    output.scene[0x134 / 4] = table_id(output.scene[0x134 / 4]);
    output.scene[0x10 / 4] = object_id(output.scene[0x10 / 4]);
    output.scene[0x6e0 / 4] = table_id(output.scene[0x6e0 / 4]);
    for (unsigned i = 0; i < 14; ++i)
        output.scene[slots[i] / 4] = object_id(output.scene[slots[i] / 4]);
    return true;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    reinterpret_cast<void (__cdecl*)()>(image + 0x2cd0)();
    if (image[0x19306] != 0xff || image[0x19307] != 0x25 ||
        image[0x1935d] != 0xff || image[0x1935e] != 0x74 ||
        !patch_jump(image + 0x19306, reinterpret_cast<void*>(&delete_child)) ||
        !patch_jump(image + 0x1935d, reinterpret_cast<void*>(&delete_allocation))) return 4;
    manager_table[1] = reinterpret_cast<Word>(&delete_manager);
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run() ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
