// Original insertion of 16-byte links into a real initialized area row.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Link = std::array<Word, 4>;
using Construct = Word (__fastcall*)(Word*);
using Insert = Word (__thiscall*)(Word*, const Link*, Word, Word);
using Grow = Word (__fastcall*)(Word*, Word, const Link*, Word, Word, Word);
using Release = Word (__thiscall*)(Word*, Word);
using Free = void (__cdecl*)(Word);
static_assert(sizeof(void*) == 4 && sizeof(Link) == 16);

static Word ptr(const void* address) { return reinterpret_cast<Word>(address); }
static void check(bool ok, unsigned line) {
    if (ok) return;
    std::fprintf(stderr, "check at line %u\n", line);
    std::abort();
}
#define CHECK(ok) check((ok), __LINE__)

constexpr Link Default = {0xfffffff0, 0xffffffff, 0x0000ffff, 0x6753c21c};
constexpr Link AutoMapLink = {0xfffffff1, 32, 0x0000ffff, 0x428e533a};
constexpr Link Next = {0xfffffff1, 59, 0x0000ffff, 0x43300000};
constexpr Link Other = {0xfffffff1, 149, 0x0000ffff, 0x3f800000};

static void run(const BYTE* image) {
    const auto construct = reinterpret_cast<Construct>(image + 0x29900);
    const auto grow = reinterpret_cast<Grow>(image + 0x4e00);
    const auto free = reinterpret_cast<Free>(image + 0x2e1ce);
    std::array<Word, 30> row{};
    CHECK(construct(row.data()) == ptr(row.data()));
    Word* const group = row.data() + 0x50 / 4;
    CHECK(group[0] == ptr(image + 0x392a8));
    const auto* const table = reinterpret_cast<const Word*>(group[0]);
    CHECK(table[0] == ptr(image + 0x4280) && table[4] == ptr(image + 0x49b0));
    const auto insert = reinterpret_cast<Insert>(table[4]);
    CHECK(insert(group, &AutoMapLink, 1, UINT32_MAX) == 1);
    CHECK(group[1] == 1 && group[2] == 17 && group[3] != 0);
    const Word original_data = group[3];
    auto* links = reinterpret_cast<const Link*>(original_data);
    CHECK(links[0] == AutoMapLink && links[1] == Default && links[16] == Default);
    const std::array<Link, 2> addition = {Next, Other};
    CHECK(insert(group, addition.data(), 2, 0) == original_data);
    CHECK(group[1] == 3 && group[2] == 17 && group[3] == original_data);
    CHECK(links[0] == Next && links[1] == Other && links[2] == AutoMapLink && links[3] == Default);
    CHECK(insert(group, nullptr, 0, 0) == 0);
    CHECK(insert(group, nullptr, 0, UINT32_MAX) == 2);
    CHECK(group[1] == 3 && group[3] == original_data);

    std::array<Link, 16> growth{};
    growth.fill(Other);
    growth[0] = AutoMapLink;
    const Word grown = insert(group, growth.data(), 16, 2);
    CHECK(grown == 19 && group[1] == 19 && group[2] == 35 && group[3] != original_data);
    links = reinterpret_cast<const Link*>(group[3]);
    CHECK(links[0] == Next && links[1] == Other);
    for (size_t i = 0; i < growth.size(); ++i) CHECK(links[i + 2] == growth[i]);
    CHECK(links[18] == AutoMapLink && links[19] == Default && links[34] == Default);
    CHECK(reinterpret_cast<Release>(table[0])(group, 0) == ptr(group));
    CHECK(group[1] == 0 && group[2] == 0 && group[3] == 0 && group[4] == 16);

    Word slot = 0;
    CHECK(grow(&slot, 0, nullptr, 0, UINT32_MAX, 0) == 0 && slot == 0);
    CHECK(grow(&slot, 0, nullptr, UINT32_MAX, UINT32_MAX, 0) == UINT32_MAX && slot == 0);
    CHECK(grow(&slot, 0, nullptr, 2, 0, 0) == 0 && slot != 0);
    links = reinterpret_cast<const Link*>(slot);
    CHECK(links[0] == Default && links[1] == Default);
    free(slot);
    std::puts("49b0 append, middle, zero, growth, 4e00 direct default and signed count");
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
