// ArealMap row lifetimes using the GOG constructors, vtables and allocator.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Allocate = Word* (__cdecl*)(Word);
using Free = void (__cdecl*)(Word*);
using Construct = Word (__fastcall*)(Word*);
using Clear = Word (__fastcall*)(Word*);
using Delete = Word (__thiscall*)(Word*, Word);
using Resize = Word (__thiscall*)(Word*, Word);
static_assert(sizeof(void*) == 4);

constexpr Word Guard = 0xcac5a171;

static Word ptr(const void* at) { return reinterpret_cast<Word>(at); }
static void check(bool ok, unsigned line) {
    if (ok) return;
    std::fprintf(stderr, "check at line %u\n", line);
    std::abort();
}
#define CHECK(value) check((value), __LINE__)

static void check_words(const Word* actual, const Word* expected, size_t count) {
    CHECK(std::equal(actual, actual + count, expected));
}

static void populate_group(const BYTE* image, Word* group, Word size) {
    const auto* table = reinterpret_cast<const Word*>(group[0]);
    CHECK(table[2] == ptr(image + 0x42d0) || table[2] == ptr(image + 0x4940));
    reinterpret_cast<Resize>(table[2])(group, size);
    CHECK(group[1] == size && group[2] == size + 16 && group[3] != 0 && group[4] == 16);
}

template<size_t N>
static void check_lifetime(const BYTE* image, const std::array<Word, N>& expected, Word ctor_rva,
                           Word delete_rva, Word dtor_rva, Word first, Word second) {
    const auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);
    const auto free = reinterpret_cast<Free>(image + 0x2e1ce);
    const auto construct = reinterpret_cast<Construct>(image + ctor_rva);
    const auto destroy = reinterpret_cast<Clear>(image + dtor_rva);
    const auto remove = reinterpret_cast<Delete>(image + delete_rva);

    std::array<Word, N + 2> stack;
    stack.fill(Guard);
    Word* const row = stack.data() + 1;
    CHECK(construct(row) == ptr(row));
    check_words(row, expected.data(), N);
    const auto* table = reinterpret_cast<const Word*>(row[0]);
    CHECK(table[0] == ptr(image + delete_rva));
    CHECK(destroy(row) == 0);
    check_words(row, expected.data(), N);
    CHECK(stack.front() == Guard && stack.back() == Guard);

    if (ctor_rva == 0x29900) {
        populate_group(image, row + first, 2);
        populate_group(image, row + second, 3);
        const Word a = row[first + 3], b = row[second + 3];
        const auto clear = reinterpret_cast<Clear>(image + 0x7590);
        CHECK(clear(row) == row[first]);
        CHECK(row[first + 1] == 0 && row[second + 1] == 0);
        CHECK(row[first + 2] == 18 && row[second + 2] == 19);
        CHECK(row[first + 3] == a && row[second + 3] == b);
        CHECK(remove(row, 0) == ptr(row));
        check_words(row, expected.data(), N);
        CHECK(stack.front() == Guard && stack.back() == Guard);
    }

    for (Word flags : {1u, 2u, 3u}) {
        const Word count = (flags & 2) ? 3 : 1;
        const Word leading = (flags & 2) ? 1 : 0;
        const Word bytes = static_cast<Word>((leading + count * N) * sizeof(Word));
        Word* const base = allocate(bytes);
        CHECK(base);
        std::fill_n(base, bytes / sizeof(Word), Guard);
        if (leading) base[0] = count;
        for (Word n = 0; n < count; ++n) {
            Word* const item = base + leading + n * N;
            CHECK(construct(item) == ptr(item));
            check_words(item, expected.data(), N);
            populate_group(image, item + first, 2 + n);
            populate_group(image, item + second, 5 + n);
        }
        const Word base_bits = ptr(base);
        CHECK(remove(base + leading, flags) == base_bits);
        if (!(flags & 1)) {
            CHECK(base[0] == count);
            for (Word n = 0; n < count; ++n) {
                check_words(base + leading + n * N, expected.data(), N);
            }
            free(base);
        }
    }
    std::printf("row %zu constructed destroyed vector-flags=1,2,3\n", N * sizeof(Word));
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
    const auto* image = reinterpret_cast<const BYTE*>(module);
    const std::array<Word, 30> first = {
        ptr(image + 0x39358), 0, 0, 0, 0, Guard, Guard, Guard,
        Guard, 0xffffffff, Guard, Guard, Guard, Guard, 0xfffffff0, 0xffffffff,
        0, 0, 0, 0, ptr(image + 0x392a8), 0, 0, 0, 16,
        ptr(image + 0x39340), 0, 0, 0, 16,
    };
    const std::array<Word, 11> second = {
        ptr(image + 0x39378), ptr(image + 0x39360), 0, 0, 0, 16,
        ptr(image + 0x39360), 0, 0, 0, 16,
    };
    check_lifetime(image, first, 0x29900, 0x6200, 0x6260, 0x50 / 4, 0x64 / 4);
    check_lifetime(image, second, 0x29eb0, 0x6570, 0x65d0, 0x04 / 4, 0x18 / 4);
    return FreeLibrary(module) ? 0 : 5;
}
