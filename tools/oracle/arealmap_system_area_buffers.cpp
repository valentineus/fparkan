// The original 16-byte system-area buffer and both inline group releases.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Item = std::array<Word, 4>;
using AllocateRows = Word (__fastcall*)(Word*, Word, const Word*);
using Construct = Word (__fastcall*)(Word*);
using Resize = Word (__thiscall*)(Word*, Word);
using Release = Word (__thiscall*)(Word*, Word);
using Free = void (__cdecl*)(Word);
static_assert(sizeof(void*) == 4);

static Word ptr(const void* address) { return reinterpret_cast<Word>(address); }
static void check(bool ok, unsigned line) {
    if (!ok) {
        std::fprintf(stderr, "check at %u\n", line);
        std::abort();
    }
}
#define CHECK(ok) check((ok), __LINE__)

static void run(const BYTE* image) {
    constexpr Item default_row{0xfffffff0, 0xffffffff, 0x0000ffff, 0x6753c21c};
    const auto allocate = reinterpret_cast<AllocateRows>(image + 0x4d10);
    const auto release_raw = reinterpret_cast<Free>(image + 0x2e1ce);
    const auto init = reinterpret_cast<Construct>(image + 0x29900);
    const std::array<Item, 2> source = {Item{0xfff1, 0xffff, 8, 16}, Item{0xfff2, 0xffff, 9, 17}};
    Word rows = 0;
    for (Word count : {0u, 0xffffffffu}) {
        CHECK(allocate(&rows, count, nullptr) == 0 && rows == 0);
    }
    const Word filled = allocate(&rows, 2, nullptr);
    CHECK(filled == rows && rows != 0);
    auto* item = reinterpret_cast<const Item*>(rows);
    CHECK(item[0] == default_row && item[1] == default_row);
    release_raw(rows);
    rows = 0;
    const Word copied = allocate(&rows, 3, source[0].data());
    CHECK(copied == rows + 3 * sizeof(Item));
    item = reinterpret_cast<const Item*>(rows);
    CHECK(item[0] == source[0] && item[1] == source[0] && item[2] == source[0]);
    release_raw(rows);

    std::array<Word, 30> row{};
    CHECK(init(row.data()) == ptr(row.data()));
    Word* const group = row.data() + 0x50 / 4;
    CHECK(group[0] == ptr(image + 0x392a8));
    const auto* const table = reinterpret_cast<const Word*>(group[0]);
    CHECK(table[0] == ptr(image + 0x4280) && table[2] == ptr(image + 0x4940));
    const auto resize = reinterpret_cast<Resize>(table[2]);
    for (Word size : {16u, 1u, 0u, static_cast<Word>(-16), 1u}) {
        const Word capacity = size + 16;
        CHECK(resize(group, size) == capacity);
        CHECK(group[1] == size && group[2] == capacity && group[4] == 16);
        CHECK((group[3] == 0) == (capacity == 0));
        item = reinterpret_cast<const Item*>(group[3]);
        for (Word n = 0; n < capacity; ++n) CHECK(item[n] == default_row);
    }
    CHECK(reinterpret_cast<Release>(table[0])(group, 0) == ptr(group));
    CHECK(group[1] == 0 && group[2] == 0 && group[3] == 0 && group[4] == 16);
    Word* const group_b = row.data() + 0x64 / 4;
    CHECK(group_b[0] == ptr(image + 0x39340));
    const auto* const other_table = reinterpret_cast<const Word*>(group_b[0]);
    CHECK(other_table[0] == ptr(image + 0x6350) && other_table[2] == ptr(image + 0x42d0));
    CHECK(reinterpret_cast<Resize>(other_table[2])(group_b, 3) == 19);
    CHECK(group_b[3] != 0);
    CHECK(reinterpret_cast<Release>(other_table[0])(group_b, 0) == ptr(group_b));
    CHECK(group_b[1] == 0 && group_b[2] == 0 && group_b[3] == 0 && group_b[4] == 16);
    std::puts("4d10 default/copy/empty, 4940 grow and replace, 4280/6350 release");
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
    run(reinterpret_cast<const BYTE*>(module));
    return FreeLibrary(module) ? 0 : 5;
}
