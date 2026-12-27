// Native x86 System constructors exercise the module-owned BuildDat arrays.
// In an MSVC x86 tools prompt, from the repository root
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\arealmap_build_dat.cpp /Fo:target\oracle\arealmap_build_dat.obj /Fe:target\oracle\arealmap-build-dat.exe
// Run in the GOG directory with the absolute ArealMap.dll path.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Allocate = Word* (__cdecl*)(Word);
using Construct = Word (__thiscall*)(Word*, Word);
using Release = Word (__fastcall*)(Word*);
static_assert(sizeof(void*) == 4);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "BuildDat check failed at %d\n", line); std::abort(); }
}
#define CHECK(x) check((x), __LINE__)
static void put(const void* data, size_t size) { CHECK(std::fwrite(data, 1, size, stdout) == size); }
static void word(Word value) { put(&value, sizeof(value)); }

static void snapshot(BYTE* image) {
    for (Word i = 0; i != 12; ++i) {
        const BYTE* group = image + 0x42ff8 + i * 0x58;
        const Word* header = reinterpret_cast<const Word*>(group + 0x40);
        const size_t length = std::strlen(reinterpret_cast<const char*>(group));
        word(static_cast<Word>(length)); put(group, length);
        CHECK(header[1] == ptr(image + 0x397e0));
        word(header[0]); word(header[2]); word(header[3]); word(header[5]);
        const auto* rows = reinterpret_cast<const Word*>(header[4]);
        CHECK(rows && rows[-1] == header[3]);
        word(rows[-1]);
        for (Word j = 0; j != header[3]; ++j) {
            const Word* row = rows + j * 3;
            CHECK(row[0] == ptr(image + 0x39be8));
            word(row[1]); word(row[2] != 0);
            if (row[2]) put(reinterpret_cast<const void*>(row[2]), row[1] + 1);
        }
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    CHECK(file);
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file); CHECK(module);
    BYTE* image = reinterpret_cast<BYTE*>(module);
    auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);
    auto construct = reinterpret_cast<Construct>(image + 0x1cfb0);
    CHECK(_setmode(_fileno(stdout), _O_BINARY) != -1);
    for (unsigned iteration = 0; iteration != 2; ++iteration) {
        Word* owner = allocate(0x2ac); CHECK(owner);
        owner[0x1c / 4] = owner[0x20 / 4] = 0;
        CHECK(construct(owner, 0) == ptr(owner));
        snapshot(image);
        auto* table = reinterpret_cast<const Word*>(owner[0]);
        CHECK(table[1] == ptr(image + 0x20d80));
        CHECK(reinterpret_cast<Release>(table[1])(owner) == 0);
    }
    CHECK(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 3;
}
