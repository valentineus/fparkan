// The two original system-area arrays and their inline descriptors.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
using AllocateRows = Word (__fastcall*)(Word*, Word, const Word*);
using Allocate = Word* (__cdecl*)(Word);
using ConstructSystem = Word (__thiscall*)(Word*, Word);
using Construct = Word (__fastcall*)(Word*);
using Resize = Word (__thiscall*)(Word*, Word);
using Release = Word (__thiscall*)(Word*, Word);
using ReleaseSystem = Word (__fastcall*)(Word*);
static_assert(sizeof(void*) == 4);

static Word ptr(const void* address) { return reinterpret_cast<Word>(address); }
static void check(bool ok, unsigned line) {
    if (!ok) {
        std::fprintf(stderr, "check at %u\n", line);
        std::abort();
    }
}
#define CHECK(ok) check((ok), __LINE__)

static void array_proof(const BYTE* image, bool primary) {
    const Word stride = primary ? 0x78 : 0x2c;
    const Word av = primary ? 0x29790 : 0x29d60;
    const auto allocate = reinterpret_cast<AllocateRows>(image + av);
    const auto construct = reinterpret_cast<Construct>(image + (primary ? 0x29900 : 0x29eb0));
    const auto destroy = reinterpret_cast<Release>(image + (primary ? 0x6200 : 0x6570));
    const Word offsets[2] = {primary ? 0x50u : 0x04u, primary ? 0x64u : 0x18u};
    Word seh;
    __asm {
        mov eax, fs:[0]
        mov seh, eax
    }
    Word rows = 0;
    for (Word empty : {0u, 0xffffffffu}) {
        CHECK(allocate(&rows, empty, nullptr) == seh && rows == 0);
    }
    const Word initialized = allocate(&rows, 2, nullptr);
    CHECK(rows != 0 && initialized == 2);
    Word* const dst = reinterpret_cast<Word*>(rows);
    CHECK(dst[-1] == 2 && dst[0] == ptr(image + (primary ? 0x39358 : 0x39378)));
    CHECK(dst[stride / 4] == dst[0]);
    CHECK(destroy(dst, 3) == rows - 4);

    std::array<Word, 60> sources;
    sources.fill(0x88776655);
    for (Word index = 0; index < 2; ++index) {
        Word* const row = sources.data() + index * stride / 4;
        CHECK(construct(row) == ptr(row));
        if (primary) row[0x14 / 4] = 0x41a00000 + index;
        for (Word group_index = 0; group_index < 2; ++group_index) {
            Word* const group = row + offsets[group_index] / 4;
            group[4] = 7 + group_index + index;
            const auto* table = reinterpret_cast<const Word*>(group[0]);
            CHECK(table[2] == ptr(image + 0x4940) || table[2] == ptr(image + 0x42d0));
            const Word count = index + 1 + group_index;
            CHECK(reinterpret_cast<Resize>(table[2])(group, count) == count + group[4]);
            const Word count_words = count * ((primary && group_index == 0) ? 4 : 1);
            auto* data = reinterpret_cast<Word*>(group[3]);
            for (Word n = 0; n < count_words; ++n) data[n] = (index + 1) * 10000 + group_index * 100 + n;
        }
    }
    rows = 0;
    const Word copied = allocate(&rows, 3, sources.data());
    CHECK(copied == 0 && rows != 0);
    const auto* cloned = reinterpret_cast<const Word*>(rows);
    CHECK(cloned[-1] == 3);
    for (Word index = 0; index < 3; ++index) {
        const Word* const row = cloned + index * stride / 4;
        if (primary) CHECK(row[0x14 / 4] == sources[0x14 / 4]);
        for (Word group_index = 0; group_index < 2; ++group_index) {
            const Word* const group = row + offsets[group_index] / 4;
            const Word* const original = sources.data() + offsets[group_index] / 4;
            CHECK(group[1] == original[1] && group[2] == original[2] && group[4] == original[4]);
            CHECK(group[3] && group[3] != original[3]);
            const size_t bytes = group[1] * ((primary && group_index == 0) ? 16 : 4);
            CHECK(std::memcmp(reinterpret_cast<const void*>(group[3]),
                              reinterpret_cast<const void*>(original[3]), bytes) == 0);
        }
    }
    CHECK(destroy(reinterpret_cast<Word*>(rows), 3) == rows - 4);
    for (Word index = 0; index < 2; ++index) {
        Word* const row = sources.data() + index * stride / 4;
        CHECK(destroy(row, 0) == ptr(row));
    }
    std::printf("%05x stride=%02x empty=seh constructed=2 copied=0 repeat_first=3\n", av, stride);
}

static void group_proof(const BYTE* image) {
    const auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);
    const auto construct = reinterpret_cast<ConstructSystem>(image + 0x1cfb0);
    Word* const owner = allocate(0x2ac);
    CHECK(owner != nullptr);
    // The isolated constructor runs before 1e0d0 and its resource writes.
    owner[0x1c / 4] = 0;
    owner[0x20 / 4] = 0;
    CHECK(construct(owner, 0) == ptr(owner));
    CHECK(owner[0] == ptr(image + 0x39810));
    auto* const primary = owner + 0x24 / 4;
    auto* const secondary = owner + 0x38 / 4;
    CHECK(primary[0] == ptr(image + 0x39994) && secondary[0] == ptr(image + 0x3997c));
    const auto* const main_table = reinterpret_cast<const Word*>(owner[0]);
    const auto* const primary_table = reinterpret_cast<const Word*>(primary[0]);
    const auto* const secondary_table = reinterpret_cast<const Word*>(secondary[0]);
    CHECK(main_table[1] == ptr(image + 0x20d80));
    CHECK(primary_table[0] == ptr(image + 0x25630) && primary_table[2] == ptr(image + 0x27210));
    CHECK(secondary_table[0] == ptr(image + 0x25680) && secondary_table[2] == ptr(image + 0x275d0));
    constexpr std::array<Word, 9> sizes = {0, 343, 378, 900, 1154, 4990, 1024, 652, 0};
    for (Word size : sizes) {
        const auto capacity1 = reinterpret_cast<Resize>(primary_table[2])(primary, size);
        const auto capacity2 = reinterpret_cast<Resize>(secondary_table[2])(secondary, size);
        CHECK(capacity1 == size + 16 && capacity2 == size + 16);
        for (const auto* group : {primary, secondary}) {
            CHECK(group[1] == size && group[2] == size + 16 && group[3] != 0 && group[4] == 16);
        }
        const auto* first = reinterpret_cast<const Word*>(primary[3]);
        const auto* second = reinterpret_cast<const Word*>(secondary[3]);
        CHECK(first[-1] == size + 16 && second[-1] == size + 16);
        for (Word i = 0; i < size + 16; ++i) {
            const auto* a = first + i * (0x78 / 4);
            const auto* b = second + i * (0x2c / 4);
            CHECK(a[0] == ptr(image + 0x39358) && a[0x4c / 4] == 0 && a[0x5c / 4] == 0 && a[0x70 / 4] == 0);
            CHECK(b[0] == ptr(image + 0x39378) && b[0x10 / 4] == 0 && b[0x24 / 4] == 0);
        }
        std::printf("system size=%u capacities=%u,%u\n", size, capacity1, capacity2);
    }
    CHECK(reinterpret_cast<Release>(primary_table[0])(primary, 0) == ptr(primary));
    CHECK(reinterpret_cast<Release>(secondary_table[0])(secondary, 0) == ptr(secondary));
    for (const auto* group : {primary, secondary}) {
        CHECK(group[1] == 0 && group[2] == 0 && group[3] == 0 && group[4] == 16);
    }
    CHECK(reinterpret_cast<ReleaseSystem>(main_table[1])(owner) == 0);
    std::puts("system rows and owner released");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea,
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    array_proof(reinterpret_cast<const BYTE*>(module), true);
    array_proof(reinterpret_cast<const BYTE*>(module), false);
    group_proof(reinterpret_cast<const BYTE*>(module));
    return FreeLibrary(module) ? 0 : 5;
}
