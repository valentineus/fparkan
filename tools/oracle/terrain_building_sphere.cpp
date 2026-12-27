// Terrain.dll +0x330a0 forwards to the mesh's +0x24 slot.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Sphere = Word (__stdcall*)(Word*, Word, Word*);
static_assert(sizeof(void*) == 4);
constexpr Word Method = 0x12345678;

struct Fixture {
    std::array<Word, 8> provider{};
    std::array<Word, 1> mesh{};
    std::array<Word, 10> table{};
    std::array<Word, 4> output{};
    Word mode{}, seed{}, calls{};
    Word* destination{};
};
static Fixture* active;

static Word __stdcall query(Word* mesh, Word mode, Word* output) {
    auto& f = *active;
    if (mesh != f.mesh.data() || mode != f.mode || output != f.destination) std::abort();
    ++f.calls;
    if (output) *output = mode ^ f.seed;
    return 0xf0000000 ^ mode ^ f.seed;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    const HMODULE terrain = GetModuleHandleW(L"Terrain.dll");
    if (!terrain) return 3;
    const auto sphere = reinterpret_cast<Sphere>(reinterpret_cast<BYTE*>(terrain) + 0x330a0);
    constexpr Word modes[] = {0, 1, 2, 3, 0x80000000, 0xffffffff};
    for (Word mode : modes) for (Word alias = 0; alias < 5; ++alias) {
        Fixture f{};
        f.mode = mode;
        f.seed = 0x7182a3b4 ^ mode ^ alias;
        f.provider[7] = reinterpret_cast<Word>(f.mesh.data());
        f.mesh[0] = reinterpret_cast<Word>(f.table.data());
        f.table[9] = reinterpret_cast<Word>(&query);
        for (Word i = 0; i < 4; ++i) f.output[i] = 0x76543210 + i;
        switch (alias) {
        case 0: f.destination = nullptr; break;
        case 1: f.destination = &f.output[1]; break;
        case 2: f.destination = &f.provider[7]; break;
        case 3: f.destination = &f.mesh[0]; break;
        case 4: f.destination = &f.table[9]; break;
        }
        active = &f;
        const Word eax = sphere(f.provider.data(), mode, f.destination);
        active = nullptr;
        const Word p = f.provider[7] == reinterpret_cast<Word>(f.mesh.data()) ? 1 : f.provider[7];
        const Word m = f.mesh[0] == reinterpret_cast<Word>(f.table.data()) ? 2 : f.mesh[0];
        const Word t = f.table[9] == reinterpret_cast<Word>(&query) ? Method : f.table[9];
        std::printf("%08x %08x %08x %08x %08x %08x %08x %08x",
            mode, alias, f.seed, eax, f.calls, p, m, t);
        for (Word word : f.output) std::printf(" %08x", word);
        std::puts("");
    }
    return std::fflush(stdout) ? 4 : 0;
}
