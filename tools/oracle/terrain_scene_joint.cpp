// Terrain.dll RVA 0x55380 through the real slot +0x40 of each scene table.
// Build x86 with /std:c++20 /Od /EHsc /W4 /WX /MT. Pass Terrain.dll --stdio.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr std::array<Word, 3> tables = {0x65a08, 0x66558, 0x66834};
constexpr size_t scene_words = 0x130 / 4;

struct GuardedScene {
    Word before;
    std::array<Word, scene_words> node;
    Word after;
};

struct Request {
    Word table;
    GuardedScene scene;
};

struct Reply {
    Word result;
    GuardedScene scene;
};

static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 316 && sizeof(Reply) == 316);

static bool run(BYTE* image, const Request& input, Reply& output) {
    if (input.table >= tables.size()) return false;
    const Word canonical_table = 0x10000000 + tables[input.table];
    if (input.scene.node[0] != canonical_table) return false;
    GuardedScene scene = input.scene;
    auto* table = image + tables[input.table];
    Word slot;
    std::memcpy(&slot, table + 0x40, sizeof(slot));
    if (slot != reinterpret_cast<Word>(image + 0x55380)) return false;
    scene.node[0] = reinterpret_cast<Word>(table);

    using Joint = Word (__stdcall *)(const Word*);
    output.result = reinterpret_cast<Joint>(slot)(scene.node.data());
    if (scene.node[0] != reinterpret_cast<Word>(table)) return false;
    scene.node[0] = canonical_table;
    output.scene = scene;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,0x96,
        0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad};
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 499712, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 3;
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        Reply output{};
        if (bytes != sizeof(input) || !run(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
