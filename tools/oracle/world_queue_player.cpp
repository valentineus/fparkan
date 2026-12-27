// x86 GOG World3D queue constructor, player number and active group.
// Build with MSVC x86, /std:c++20 /EHsc /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <bit>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Queue = Word* (__cdecl*)();
using Player = Word (__cdecl*)();
using Release = Word (__fastcall*)(Word*);
using NewNet = Word* (__stdcall*)(Word, Word);
static_assert(sizeof(void*) == 4);

static void check(bool condition, const char* name) {
    if (!condition) {
        std::fprintf(stderr, "failed: %s\n", name);
        std::exit(2);
    }
}

static Word* player_number;
static Word next_number;

// Interpose only the borrowed Net mode callback to observe the subsequent
// World3D address calculation with a nonzero and a wrapping input.
static Word __fastcall change_number_at_mode(Word* owner, Word) {
    *player_number = next_number;
    return owner[0x3858 / 4];
}

static Word* state(HMODULE image, Word offset) {
    auto* address = reinterpret_cast<Word*>(reinterpret_cast<BYTE*>(image) + offset);
    MEMORY_BASIC_INFORMATION info{};
    check(VirtualQuery(address, &info, sizeof(info)) != 0 && info.AllocationBase == image &&
          info.State == MEM_COMMIT && (info.Protect == PAGE_READWRITE ||
          info.Protect == PAGE_WRITECOPY), "writable World3D state");
    return address;
}

static HMODULE load(const wchar_t* path, DWORD size, const std::array<BYTE, 32>& sha) {
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(path, size, sha, absolute);
    if (!file) return nullptr;
    const HMODULE image = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    return image;
}

int wmain(int argc, wchar_t** argv) {
    check(argc == 3, "expected Net.dll and World3D.dll paths");
    constexpr std::array<BYTE, 32> net_sha = {
        0x91,0x93,0xe9,0x43,0x60,0x64,0xb0,0xb3,0x04,0x4f,0x7e,0x5f,0x22,0xb9,0x85,0xe1,
        0x96,0xe5,0xec,0x96,0xd0,0xfa,0x87,0x3e,0x82,0xd5,0x6b,0x35,0xec,0x32,0xfa,0xad,
    };
    constexpr std::array<BYTE, 32> world_sha = {
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    const HMODULE net = load(argv[1], 94208, net_sha);
    check(net != nullptr, "load Net");
    const HMODULE world = load(argv[2], 208896, world_sha);
    check(world != nullptr, "load World3D");
    const auto create = std::bit_cast<Queue>(GetProcAddress(world, "CreateQueue"));
    const auto get = std::bit_cast<Player>(GetProcAddress(world, "GetNetPlayerNum"));
    const auto base = reinterpret_cast<Word>(world);
    check(reinterpret_cast<Word>(create) == base + 0x51f0 &&
          reinterpret_cast<Word>(get) == base + 0x9110, "World3D exports");
    Word& number = *state(world, 0xa5940);
    Word& local_id = *state(world, 0x13b2fc);
    Word& mode = *state(world, 0x2a470);
    Word& flag = *state(world, 0x7951b4);
    constexpr std::array<Word, 5> values{0, 7, 0xff, 0x80000181, UINT32_MAX};
    for (const Word value : values) {
        number = value;
        check(get() == value && number == value, "GetNetPlayerNum preserves all bits");
    }
    local_id = 0x55555555;
    flag = 0x12345678;
    Word* const queue = create();
    check(queue && get() == 0 && local_id == 0 && mode == UINT32_MAX && flag == 0,
          "constructor reset");
    for (Word player = 0; player < 8; ++player) {
        const Word stride = player * 0xc7f8c;
        check(*state(world, 0x161be8 + stride) == (player == 0 ? 1u : 0u) &&
              *state(world, 0x161be4 + stride) == (player == 0 ? 0u : 1u), "group selection");
    }
    number = 7;
    local_id = 0x11223344;
    check(create() == queue && get() == 7 && local_id == 0x11223344, "existing queue preserves state");
    const auto* table = reinterpret_cast<const Word*>(queue[0]);
    check(table[1] == base + 0x5550, "queue release slot");
    check(std::bit_cast<Release>(table[1])(queue) == 0, "queue release");
    check(get() == 7 && local_id == 0x11223344, "release preserves player state");
    Word* const next = create();
    check(next && get() == 0 && local_id == 0, "new queue resets player state");
    const auto* next_table = reinterpret_cast<const Word*>(next[0]);
    check(std::bit_cast<Release>(next_table[1])(next) == 0, "second queue release");

    const auto new_net = std::bit_cast<NewNet>(GetProcAddress(net, "CreateNetworkInstance"));
    check(reinterpret_cast<Word>(new_net) == reinterpret_cast<Word>(net) + 0x7820, "Net export");
    player_number = &number;
    for (const Word value : {3u, 0x40000003u}) {
        Word* const owner = new_net(0, 0);
        check(owner != nullptr, "borrowed Net owner");
        const Word original_table = owner[0];
        std::array<Word, 32> methods{};
        std::copy_n(reinterpret_cast<const Word*>(original_table), methods.size(), methods.begin());
        methods[0x30 / 4] = reinterpret_cast<Word>(&change_number_at_mode);
        owner[0] = reinterpret_cast<Word>(methods.data());
        next_number = value;
        flag = 0x12345678;
        Word* const selected = create();
        check(selected && get() == value && flag == 0, "callback changes selected player");
        for (Word player = 0; player < 8; ++player) {
            const Word stride = player * 0xc7f8c;
            check(*state(world, 0x161be8 + stride) == (player == 3 ? 1u : 0u) &&
                  *state(world, 0x161be4 + stride) == (player == 3 ? 0u : 1u),
                  "wrapped group selection");
        }
        owner[0] = original_table;
        const auto* selected_table = reinterpret_cast<const Word*>(selected[0]);
        flag = 0x87654321;
        check(std::bit_cast<Release>(selected_table[1])(selected) == 0 && flag == 0,
              "release flag reset");
        const auto* net_table = reinterpret_cast<const Word*>(original_table);
        std::bit_cast<Release>(net_table[1])(owner);
    }
    std::puts("getter=5 raw values; constructor=reset; groups=8; reuse=preserved; recreate=reset; wrapped=2");
    check(FreeLibrary(world) && FreeLibrary(net), "unload");
}
