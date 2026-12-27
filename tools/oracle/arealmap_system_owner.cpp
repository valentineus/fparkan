// ArealMap.dll RVA 0x1cfb0, 0x1d560 and 0x24cd0. Standalone x86 oracle.
// Build from a Visual Studio x86 tools prompt
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\arealmap_system_owner.cpp /Fo:target\tmp\arealmap-system-owner.obj /Fe:target\tmp\arealmap-system-owner.exe
// Run from the GOG directory with the absolute ArealMap.dll path as argument.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
using Allocate = void* (__cdecl*)(Word);
using Free = void (__cdecl*)(void*);
using Construct = Word (__thiscall*)(Word*, Word);
using Delete = Word (__thiscall*)(Word*, Word);
static_assert(sizeof(void*) == 4);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }

static constexpr std::array<Word, 8> groups = {0x16c, 0x180, 0x1d0, 0x1e4, 0x258, 0x26c, 0x284, 0x298};

static Word normalize_table(Word value, Word image) {
    check(value >= image && value < image + 0x50000);
    return 0x10000000 + (value - image);
}

static bool table_offset(Word offset) {
    constexpr std::array<Word, 32> offsets = {
        0,4,8,0x24,0x38,0x4c,0x60,0x78,0x8c,0xa0,0xb4,0xc8,0xe8,0xf8,0x10c,0x120,
        0x134,0x148,0x168,0x16c,0x180,0x1b8,0x1cc,0x1d0,0x1e4,0x20c,0x220,0x254,
        0x258,0x26c,0x280,0x284
    };
    if (offset == 0x298) return true;
    for (Word table : offsets) if (offset == table) return true;
    return false;
}

static void snapshot(const char* label, const Word* owner, Word image, bool live) {
    std::printf("%s", label);
    for (Word offset = 0; offset < 0x2ac; offset += 4) {
        Word value = owner[offset / 4];
        for (Word group : groups) {
            if (offset == group + 0xc && live && value) value = 0x80000000 | group;
        }
        if (table_offset(offset)) value = normalize_table(value, image);
        std::printf(" %08x", value);
    }
    std::puts("");
}

static void run(HMODULE module) {
    const Word image = ptr(module);
    const auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);
    const auto release = reinterpret_cast<Free>(image + 0x2e1ce);
    const auto construct = reinterpret_cast<Construct>(image + 0x1cfb0);
    const auto destroy = reinterpret_cast<Delete>(image + 0x24cd0);
    const auto* counters = reinterpret_cast<const Word*>(image + 0x42d88);
    const std::array<Word, 3> before = {counters[0], counters[1], counters[2]};
    auto* owner = static_cast<Word*>(allocate(0x2ac));
    check(owner != nullptr);
    std::memset(owner, 0xcc, 0x2ac);
    owner[0x1c / 4] = owner[0x20 / 4] = 0;
    check(construct(owner, 0x1234) == ptr(owner));
    const std::array<Word, 3> constructed = {counters[0], counters[1], counters[2]};
    snapshot("FP-C", owner, image, true);
    for (Word group : groups) {
        std::printf("FP-G %08x", group);
        for (Word index = 0; index < 5; ++index) {
            Word value = owner[group / 4 + index];
            if (index == 3 && value) value = 0x80000000 | group;
            if (index == 0) value = normalize_table(value, image);
            std::printf(" %08x", value);
        }
        std::puts("");
    }
    check(destroy(owner, 0) == ptr(owner));
    snapshot("FP-D", owner, image, false);
    std::printf("FP-T");
    for (Word value : before) std::printf(" %08x", value);
    for (Word value : constructed) std::printf(" %08x", value);
    for (Word index = 0; index < 3; ++index) std::printf(" %08x", counters[index]);
    std::puts("");
    release(owner);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    run(module);
    return FreeLibrary(module) ? 0 : 5;
}
