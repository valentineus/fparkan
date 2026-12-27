// Native x86 comparisons for ArealMap's system row arrays.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 5>;
static_assert(sizeof(void*) == 4 && sizeof(Row) == 20);
static constexpr Word ImageBase = 0x10000000;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check_at(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "system rows failed at line %d\n", line);
        std::abort();
    }
}
#define check(ok) check_at((ok), __LINE__)

static bool read_words(void* dest, size_t size) {
    const size_t n = std::fread(dest, 1, size, stdin);
    if (n == 0 && std::feof(stdin)) return false;
    check(n == size);
    return true;
}
static void write_words(const void* src, size_t size) {
    check(std::fwrite(src, 1, size, stdout) == size);
}

static void grow_cases(const BYTE* image) {
    using Construct = Word (__fastcall*)(Word*);
    using Grow = Word (__thiscall*)(Word*, Word);
    using Delete = Word (__thiscall*)(Word*, Word);
    using Allocate = Word (__cdecl*)(Word);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2c890);
    const auto grow = reinterpret_cast<Grow>(const_cast<BYTE*>(image) + 0x54a0);
    const auto destroy = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x5400);
    const auto allocate = reinterpret_cast<Allocate>(const_cast<BYTE*>(image) + 0x2e244);
    std::array<Word, 4> input{};
    while (read_words(input.data(), sizeof(input))) {
        const auto [size, step, old, seed] = input;
        check(old <= 1);
        const Word cap = step + size;
        check(static_cast<std::int32_t>(cap) <= 64);
        Row row{};
        check(construct(row.data()) == ptr(row.data()));
        row[1] = seed;
        row[2] = seed ^ 0xa5a55a5a;
        row[4] = step;
        if (old) {
            row[3] = allocate(16);
            check(row[3] != 0);
        }
        const Word eax = grow(row.data(), size);
        check(row[0] == ptr(image + 0x392dc));
        const Word normalized_eax = row[3] && eax == row[3] ? 0xfedcba98 : eax;
        const std::array<Word, 6> result = {
            normalized_eax, ImageBase + 0x392dc, row[1], row[2], row[3] != 0, row[4]
        };
        write_words(result.data(), sizeof(result));
        check(destroy(row.data(), 0) == ptr(row.data()));
        check(row[1] == 0 && row[2] == 0 && row[3] == 0 && row[4] == step);
    }
}

static std::array<Word, 20> owner_snapshot(const BYTE* image, const std::array<Word, 20>& storage,
                                            bool live) {
    auto result = storage;
    auto* owner = result.data() + 2;
    check(owner[0] == ptr(image + 0x39ba4));
    check(owner[1] == ptr(image + 0x39ba8) && owner[6] == ptr(image + 0x39ba8));
    owner[0] = ImageBase + 0x39ba4;
    owner[1] = owner[6] = ImageBase + 0x39ba8;
    if (live) {
        check(owner[4] && owner[9] && owner[4] != owner[9]);
        owner[4] = 1;
        owner[9] = 2;
    } else {
        check(owner[4] == 0 && owner[9] == 0);
    }
    return result;
}

static void owner_cases(const BYTE* image) {
    using Construct = Word (__fastcall*)(Word*);
    using Destroy = Word (__fastcall*)(Word*);
    using NetNumber = Word (__cdecl*)();
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2b0c0);
    const auto destroy = reinterpret_cast<Destroy>(const_cast<BYTE*>(image) + 0x2b1d0);
    const auto net = reinterpret_cast<NetNumber>(const_cast<BYTE*>(image) + 0x2c8ee);
    Word seed;
    while (read_words(&seed, sizeof(seed))) {
        std::array<Word, 20> storage{};
        for (Word i = 0; i < storage.size(); ++i) storage[i] = seed + i * 0x9e3779b9u;
        Word* const owner = storage.data() + 2;
        check(construct(owner) == ptr(owner));
        const Word player = net();
        check(owner[15] == ((player & 0x7f) << 24));
        const auto before = owner_snapshot(image, storage, true);
        write_words(&player, sizeof(player));
        write_words(before.data(), sizeof(before));
        for (Word group = 0; group < 2; ++group) {
            const Word active = group ? 128 : 32;
            const Word* rows = reinterpret_cast<const Word*>(owner[group ? 9 : 4]);
            check(rows[-1] == active + 1);
            for (Word i = 0; i <= active; ++i) {
                Word* row = const_cast<Word*>(rows + i * 5);
                check(row[0] == ptr(image + 0x392dc));
                check(row[1] == 0 && row[2] == (i < active ? 8u : 0u));
                check((row[3] != 0) == (i < active) && row[4] == (i < active ? 4u : 16u));
                Row output{ImageBase + 0x392dc, row[1], row[2], row[3] != 0, row[4]};
                write_words(output.data(), sizeof(output));
                row[1] = seed ^ i;
                row[2] = seed + i;
                row[4] = seed - i;
            }
        }
        const Word first_base = owner[4] - 4;
        check(destroy(owner) == first_base);
        const auto after = owner_snapshot(image, storage, false);
        write_words(after.data(), sizeof(after));
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool grow = std::wcscmp(argv[2], L"--grow-stdio") == 0;
    const bool owner = std::wcscmp(argv[2], L"--owner-stdio") == 0;
    if (!grow && !owner) return 2;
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
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    if (grow) grow_cases(reinterpret_cast<const BYTE*>(module));
    else owner_cases(reinterpret_cast<const BYTE*>(module));
    return FreeLibrary(module) ? 0 : 5;
}
