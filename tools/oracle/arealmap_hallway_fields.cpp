// ArealMap.dll +bad0/+bc60, with distinct live row and item arrays.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Field = Word (__stdcall*)(void*, const Word*);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static void print_address(Word address, const std::array<Word, 0x38 * 3 / 4>& rows,
                          const std::array<Word, 0x5c * 3 / 4>& items) {
    if (!address) { std::printf("0 0 "); return; }
    if (address >= ptr(rows.data()) && address < ptr(rows.data()) + sizeof(rows)) {
        std::printf("1 %x ", address - ptr(rows.data())); return;
    }
    if (address >= ptr(items.data()) && address < ptr(items.data()) + sizeof(items)) {
        std::printf("2 %x ", address - ptr(items.data())); return;
    }
    std::abort();
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,
        0x19,0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    HMODULE image = map_gog_image(argv[1], 294912, sha);
    if (!image) return 3;
    auto provider = reinterpret_cast<Field>(reinterpret_cast<BYTE*>(image) + 0xbad0);
    auto label = reinterpret_cast<Field>(reinterpret_cast<BYTE*>(image) + 0xbc60);
    std::array<Word, 0x58 / 4> hall{};
    std::array<Word, 0x38 * 3 / 4> rows{};
    std::array<Word, 0x5c * 3 / 4> items{};
    hall[0x28 / 4] = ptr(items.data());
    hall[0x50 / 4] = ptr(rows.data());
    rows[0] = 2; rows[0x38 / 4] = 0; rows[0x70 / 4] = 1;
    const auto old_hall = hall;
    const auto old_rows = rows;
    const auto old_items = items;
    for (Word kind = 0; kind < 16; ++kind) for (Word index = 0; index < 3; ++index) {
        const std::array<Word, 2> reference = {(index << 16) | kind, 0xdeadbeef};
        Word p = provider(hall.data(), reference.data());
        Word l = label(hall.data(), reference.data());
        if (hall != old_hall || rows != old_rows || items != old_items) std::abort();
        std::printf("%x %x ", kind, index);
        print_address(p, rows, items);
        print_address(l, rows, items);
        std::printf("\n");
    }
    return FreeLibrary(image) ? 0 : 4;
}
