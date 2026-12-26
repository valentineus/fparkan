// From an x86 MSVC developer prompt in the project root:
// cl /nologo /std:c++20 /O2 /W4 /WX /MT /EHsc /arch:IA32 /Itools\oracle /Fo:target\oracle\control_weapon_fire.obj /Fe:target\oracle\control_weapon_fire.exe tools\oracle\control_weapon_fire.cpp
// FPARKAN_CONTROL_WEAPON_FIRE_ORACLE may override the executable path in the Rust test.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Entry = Word (__thiscall*)(void*, Word);
constexpr size_t request_words = 22;
constexpr size_t reply_words = 34;
using Packet = std::array<Word, request_words>;
using Reply = std::array<Word, 4 * reply_words>;

bool run(BYTE* base, const Packet& in, Reply& out) {
    if (in[14] > 4 || in[21] < 1 || in[21] > 4 || in[5] > 0xff || (in[20] & 6) == 6)
        return false;
    const auto entry = reinterpret_cast<Entry>(base + 0x2a190);
    std::array<Word, 0x184 / 4> weapon{};
    std::array<std::array<Word, 5>, 2> tracks{{
        {0, 0x3e000000, 0x3f800000, 0x3e800000, 0xa3a4a505},
        {1, in[2], in[3], in[4], 0x5a6b7c00 | in[5]},
    }};
    std::array<std::array<Word, 8>, 2> authors{};
    authors[1][6] = in[6];
    const std::array<std::array<Word, 5>, 2> bindings{{
        {reinterpret_cast<Word>(&authors[0]), 8, 0, 99, 0},
        {reinterpret_cast<Word>(&authors[1]), 8, 0, 15, in[7]},
    }};
    const std::array<Word, 2> table{0x12345678, reinterpret_cast<Word>(bindings.data())};
    const std::array<Word, 4> descriptor{0, 0, 0, in[12]};
    std::array<Word, 2> map{0xdeadbeef, in[0]};
    std::array<Word, 0x620 / 4> owner{};
    const std::array<Word, 4> keys{in[15], in[16], in[17], in[18]};
    const Word empty_effect_list = 0;
    std::array<Word, 4> effects{};
    effects.fill(reinterpret_cast<Word>(&empty_effect_list));
    owner[0x450 / 4] = reinterpret_cast<Word>(effects.data());
    owner[0x454 / 4] = in[14];
    owner[0x460 / 4] = reinterpret_cast<Word>(keys.data());
    owner[0x618 / 4] = 0xab;

    weapon[0] = reinterpret_cast<Word>(base + 0x3cbd8);
    weapon[0x08 / 4] = in[13];
    weapon[0x0c / 4] = in[8];
    weapon[0x10 / 4] = in[9];
    weapon[0x14 / 4] = in[10];
    weapon[0x1c / 4] = reinterpret_cast<Word>(tracks.data());
    weapon[0x20 / 4] = static_cast<Word>(tracks.size());
    weapon[0x28 / 4] = reinterpret_cast<Word>(table.data());
    weapon[0x3c / 4] = reinterpret_cast<Word>(owner.data());
    weapon[0x48 / 4] = reinterpret_cast<Word>(descriptor.data());
    weapon[0x64 / 4] = in[11];
    weapon[0x124 / 4] = in[1];
    weapon[0x12c / 4] = reinterpret_cast<Word>(map.data());
    if (in[20] & 2) weapon[0x130 / 4] = 'W';
    if (in[20] & 4) weapon[0x150 / 4] = 'B';
    const auto old_weapon = weapon;
    const auto old_tracks = tracks;
    const auto old_authors = authors;
    const auto old_owner = owner;
    alignas(16) BYTE caller[512];
    Word x87[27]{0x007f, 0, 0xffff};
    const Word seed = in[19];
    const Word has_seed = in[20] & 1;
    const Word mxcsr = 0x1f80;
    for (size_t i = 0; i < in[21]; ++i) {
        Word out_mxcsr;
        __asm fxsave caller
        __asm frstor x87
        __asm ldmxcsr mxcsr
        if (i == 0 && has_seed != 0) { __asm fld dword ptr seed }
        const Word eax = entry(weapon.data(), 1);
        __asm stmxcsr out_mxcsr
        __asm fnsave x87
        __asm fxrstor caller
        if ((x87[0] & 0xffff) != 0x007f || out_mxcsr != mxcsr) return false;

        Word* reply = out.data() + i * reply_words;
        reply[0] = map[1];
        reply[1] = weapon[0x124 / 4];
        reply[2] = tracks[1][1];
        reply[3] = tracks[1][2];
        reply[4] = tracks[1][3];
        reply[5] = weapon[0x0c / 4];
        reply[6] = weapon[0x10 / 4];
        reply[7] = weapon[0x14 / 4];
        reply[8] = owner[0x384 / 4] >> 24;
        const Word status = x87[1] & 0xffff;
        if (map[1] >= 1 && map[1] <= 3 && (status & 0x4100) == 0) {
            const Word expected = (bindings[1][0] & 0xffff0000) | (status & 0xff00);
            if (eax != expected) return false;
            reply[9] = 1;
            reply[10] = eax & 0xffff;
        } else {
            reply[10] = eax;
        }
        reply[11] = status;
        reply[12] = x87[2] & 0xffff;
        reply[13] = out_mxcsr;
        std::memcpy(reply + 14, x87 + 7, 80);
    }

    auto expected_weapon = old_weapon;
    expected_weapon[0x10 / 4] = weapon[0x10 / 4];
    expected_weapon[0x124 / 4] = weapon[0x124 / 4];
    auto expected_tracks = old_tracks;
    for (size_t i = 1; i <= 3; ++i) expected_tracks[1][i] = tracks[1][i];
    auto expected_owner = old_owner;
    expected_owner[0x384 / 4] = owner[0x384 / 4] & 0xff000000;
    return weapon == expected_weapon && tracks == expected_tracks && owner == expected_owner &&
           map[0] == 0xdeadbeef && authors == old_authors;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE image = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e,
    });
    if (!image) return 3;
    auto* base = reinterpret_cast<BYTE*>(image);
    for (;;) {
        Packet request{};
        Reply reply{};
        const size_t read = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(request)) return 4;
        if (!run(base, request, reply)) return 5;
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 6;
    }
    FreeLibrary(image);
    return std::fflush(stdout) == 0 ? 0 : 7;
}
