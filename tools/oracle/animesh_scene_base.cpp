// AniMesh.dll +0x17760, non-null output and aliases.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>

using Word = std::uint32_t;
using Children = Word (__stdcall*)(Word*, Word*);
static_assert(sizeof(void*) == 4);

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    const auto children = reinterpret_cast<Children>(reinterpret_cast<BYTE*>(module) + 0x17760);
    constexpr Word lists[] = {0, 0x89abcdef, 0xffffffff, 0x80000001};
    constexpr Word counts[] = {0, 1, 0x7fffffff, 0x80000000, 0xffffffff};
    for (Word list : lists) for (Word count : counts) for (Word mode = 0; mode < 6; ++mode) {
        const Word seed = 0x7182a3b4 ^ list ^ count ^ mode;
        std::array<Word, 8> scene;
        std::array<Word, 3> separate;
        for (Word i = 0; i < scene.size(); ++i) scene[i] = seed + i * 0x9e3779b9;
        for (Word i = 0; i < separate.size(); ++i) separate[i] = ~seed + i * 0x9e3779b9;
        scene[4] = list;
        scene[5] = count;
        auto* bytes = reinterpret_cast<BYTE*>(scene.data());
        auto* other = reinterpret_cast<BYTE*>(separate.data());
        const std::array<BYTE*, 6> outputs = {
            other + 4, bytes + 0x10, bytes + 0x14, bytes + 0x11, bytes + 0x13, other + 1
        };
        const Word eax = children(scene.data(), reinterpret_cast<Word*>(outputs[mode]));
        std::printf("B %08x %08x %08x %08x %08x", list, count, mode, seed, eax);
        for (Word word : scene) std::printf(" %08x", word);
        for (Word word : separate) std::printf(" %08x", word);
        std::puts("");
    }
    return std::fflush(stdout) ? 4 : 0;
}
