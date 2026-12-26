// Run the GOG system loader with the original offline queue and one stock Land.map.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <float.h>
#include <fstream>
#include <io.h>

using Word = std::uint32_t;
using NewNet = Word* (__stdcall*)(Word, Word);
using GetNet = Word* (__stdcall*)(Word);
using SetupNet = Word (__thiscall*)(Word*, Word, Word, Word, Word);
using Release = Word (__fastcall*)(Word*);
using Queue = Word* (__cdecl*)();
using Classes = Word* (__stdcall*)(Word*, Word, Word*);
using First = Word (__stdcall*)(Word*);
using CreateSystem = Word* (__stdcall*)(Word, const char*, Word);
using Query = Word (__fastcall*)(Word*, Word, Word*);
using Count = Word (__stdcall*)(Word*);
static_assert(sizeof(void*) == 4);

struct Reply {
    std::array<Word, 12> fields;
    std::vector<Word> descriptors;
    std::vector<BYTE> payload;
    std::vector<Word> links;
};

static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }
static void check(bool ok, unsigned line) {
    if (ok) return;
    std::fprintf(stderr, "check at line %u\n", line);
    std::abort();
}
#define CHECK(value) check((value), __LINE__)

static HMODULE load(const wchar_t* file, DWORD size, const std::array<BYTE, 32>& sha) {
    std::vector<wchar_t> path;
    const HANDLE handle = open_gog_image(file, size, sha, path);
    if (!handle) return nullptr;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(handle);
    return module;
}

template<class T> static T read(const BYTE* at) {
    T result;
    std::memcpy(&result, at, sizeof(result));
    return result;
}

static Reply replay(HMODULE ngi, HMODULE arealmap, const char* filename, bool include_links) {
    std::ifstream input(filename, std::ios::binary | std::ios::ate);
    const auto length = input.tellg();
    CHECK(length >= 80 && length <= 4 * 1024 * 1024);
    std::vector<BYTE> file(static_cast<size_t>(length));
    input.seekg(0);
    input.read(reinterpret_cast<char*>(file.data()), length);
    CHECK(input.good());
    const BYTE* const directory = file.data() + file.size() - 64;
    CHECK(read<Word>(file.data()) == 0x7365524e && read<Word>(file.data() + 8) == 1);
    CHECK(read<Word>(directory) == 12);
    const Word areas = read<Word>(directory + 4);
    const Word raw_size = read<Word>(directory + 0xc);
    const Word raw_offset = read<Word>(directory + 0x38);
    CHECK(raw_offset >= 16 && raw_offset <= file.size() - 64);
    CHECK(raw_size <= file.size() - 64 - raw_offset);

    const auto create = reinterpret_cast<CreateSystem>(GetProcAddress(arealmap, "CreateSystemArealMap"));
    CHECK(reinterpret_cast<Word>(create) == ptr(arealmap) + 0x14440);
    const auto* const rng = reinterpret_cast<const Word*>(ptr(arealmap) + 0x3ffcc);
    const Word rng_before = *rng;
    // Pre-registration class 3 is empty. The loader's borrowed scene is unused.
    Word* const secondary = create(0, filename, 0);
    const Word rng_after = *rng;
    CHECK(secondary && secondary[0] == ptr(arealmap) + 0x397f8);
    const auto* subtable = reinterpret_cast<const Word*>(secondary[0]);
    CHECK(subtable[0] == ptr(arealmap) + 0x20c60);
    Word value = 0;
    const Word query = reinterpret_cast<Query>(subtable[0])(secondary, 0x302, &value);
    CHECK(query == 1);
    auto* const system = reinterpret_cast<Word*>(value);
    CHECK(system && system + 2 == secondary && system[0] == ptr(arealmap) + 0x39810);
    const auto* const main_table = reinterpret_cast<const Word*>(system[0]);
    CHECK(main_table[1] == ptr(arealmap) + 0x20d80 && main_table[5] == ptr(arealmap) + 0x20300);
    CHECK(reinterpret_cast<Count>(main_table[5])(system) == areas);
    const auto* const library = reinterpret_cast<const Word*>(system[0x1c / 4]);
    CHECK(library && library[0] == ptr(ngi) + 0x318bc);
    const auto* const payload = reinterpret_cast<const BYTE*>(system[0x20 / 4]);
    CHECK(payload);
    const Word width = system[0x1bc / 4], height = system[0x1c0 / 4];
    CHECK(width == 128 && height == 128);
    const auto* const descriptors = reinterpret_cast<const Word*>(system[0x1c4 / 4]);
    const auto* const lists = reinterpret_cast<const BYTE*>(system[0x1c8 / 4]);
    CHECK(descriptors && lists >= payload + 8 && lists < payload + raw_size);
    CHECK(read<Word>(lists - 8) == width && read<Word>(lists - 4) == height);
    size_t cursor = static_cast<size_t>(lists - payload);
    const size_t lists_offset = cursor;
    const BYTE* disk = file.data() + raw_offset;
    CHECK(std::memcmp(lists - 8, disk + lists_offset - 8, raw_size - lists_offset + 8) == 0);
    Word prefix_changes = 0;
    for (size_t offset = 0; offset < lists_offset - 8; ++offset) {
        if (payload[offset] != disk[offset]) ++prefix_changes;
    }
    for (Word x = 0; x < width; ++x) {
        for (Word y = 0; y < height; ++y) {
            CHECK(cursor + 2 <= raw_size);
            const auto count = read<std::uint16_t>(payload + cursor);
            const Word offset = static_cast<Word>((cursor - lists_offset) / 2 + 1);
            CHECK(descriptors[y * width + x] == ((Word(count) << 22) | offset));
            cursor += 2 + 2 * count;
        }
    }
    CHECK(cursor == raw_size);
    const Word descriptor_count = width * height;
    Reply reply = {
        {query, ptr(secondary) - value, areas, raw_size, width, height,
         static_cast<Word>(lists_offset), descriptor_count, 0, prefix_changes,
         rng_before, rng_after},
        {descriptors, descriptors + descriptor_count},
        {payload, payload + raw_size},
        {},
    };
    if (include_links) {
        const auto* rows = reinterpret_cast<const Word*>(system[0x30 / 4]);
        CHECK(rows && rows[-1] >= areas);
        for (Word i = 0; i < areas; ++i) {
            const Word* row = rows + i * (0x78 / 4);
            CHECK(row[0] == ptr(arealmap) + 0x39358);
            CHECK(row[0x4c / 4] == 0 && row[0x68 / 4] == 0);
            CHECK(row[0x50 / 4] == ptr(arealmap) + 0x392a8);
            const Word count = row[0x54 / 4], capacity = row[0x58 / 4], address = row[0x5c / 4];
            CHECK(count <= capacity && (capacity == 0) == (address == 0));
            CHECK(row[0x44 / 4] == (count ? address : 0));
            const std::array<Word, 14> state = {
                row[0x24 / 4], row[0x28 / 4], row[0x2c / 4], row[0x30 / 4], row[0x34 / 4],
                row[0x38 / 4], row[0x3c / 4], row[0x40 / 4], Word(count != 0), row[0x48 / 4],
                Word(row[0x4c / 4] != 0), row[0x50 / 4] - ptr(arealmap), count, capacity,
            };
            reply.links.insert(reply.links.end(), state.begin(), state.end());
            if (capacity) {
                const auto* records = reinterpret_cast<const Word*>(address);
                reply.links.insert(reply.links.end(), records, records + 4 * capacity);
            }
        }
    }
    const Word released = reinterpret_cast<Release>(main_table[1])(system);
    CHECK(released == 0);
    reply.fields[8] = released;
    return reply;
}

int wmain(int argc, wchar_t** argv) {
    if (argc < 2) return 2;
    const bool include_links = std::wcscmp(argv[1], L"--links") == 0;
    const int first_map = include_links ? 2 : 1;
    if (argc <= first_map) return 2;
    constexpr std::array<BYTE, 32> net_sha = {
        0x91,0x93,0xe9,0x43,0x60,0x64,0xb0,0xb3,0x04,0x4f,0x7e,0x5f,0x22,0xb9,0x85,0xe1,
        0x96,0xe5,0xec,0x96,0xd0,0xfa,0x87,0x3e,0x82,0xd5,0x6b,0x35,0xec,0x32,0xfa,0xad,
    };
    constexpr std::array<BYTE, 32> world_sha = {
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    constexpr std::array<BYTE, 32> arealmap_sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea,
    };
    constexpr std::array<BYTE, 32> ngi_sha = {
        0xba,0xb9,0x84,0x0d,0x94,0xf4,0xe4,0xe7,0x4f,0xfc,0x26,0x67,0x77,0x24,0xfa,0x89,
        0x6c,0xf4,0x82,0x38,0x45,0x50,0x4d,0x09,0xa9,0xe0,0x25,0xf8,0x00,0x16,0xed,0xf5,
    };
    const HMODULE ngi = load(L"Ngi32.dll", 253952, ngi_sha);
    const HMODULE net = load(L"Net.dll", 94208, net_sha);
    const HMODULE world = load(L"World3D.dll", 208896, world_sha);
    const HMODULE arealmap = load(L"ArealMap.dll", 294912, arealmap_sha);
    CHECK(ngi && net && world && arealmap);
    const auto create_net = reinterpret_cast<NewNet>(GetProcAddress(net, "CreateNetworkInstance"));
    const auto get_net = reinterpret_cast<GetNet>(GetProcAddress(net, "GetNetworkInterface"));
    const auto create_queue = reinterpret_cast<Queue>(GetProcAddress(world, "CreateQueue"));
    const auto get_queue = reinterpret_cast<Queue>(GetProcAddress(world, "GetQueue"));
    CHECK(reinterpret_cast<Word>(create_net) == ptr(net) + 0x7820);
    CHECK(reinterpret_cast<Word>(create_queue) == ptr(world) + 0x51f0);
    CHECK(get_net(0) == nullptr && get_queue() == nullptr);
    Word* const net_owner = create_net(0, 0);
    CHECK(net_owner && get_net(0) == net_owner && net_owner[0] == ptr(net) + 0xe6d8);
    const auto* net_table = reinterpret_cast<const Word*>(net_owner[0]);
    CHECK(net_table[1] == ptr(net) + 0x4d90 && net_table[2] == ptr(net) + 0x4ad0);
    CHECK(reinterpret_cast<SetupNet>(net_table[2])(net_owner, 0, 0, 0, 0) == ptr(net_owner) + 16);

    Word* const queue = create_queue();
    CHECK(queue && get_queue() == queue && queue[0] == ptr(world) + 0x20a18);
    CHECK(queue[3] == ptr(net_owner) && (queue[4] & 0xff) == 0);
    const auto* qtable = reinterpret_cast<const Word*>(queue[0]);
    CHECK(qtable[1] == ptr(world) + 0x5550 && qtable[0x30 / 4] == ptr(world) + 0x79d0);
    CHECK(qtable[0x34 / 4] == ptr(world) + 0x7a00);
    Word three_count = 1;
    CHECK(reinterpret_cast<Classes>(qtable[0x34 / 4])(queue, 3, &three_count) && three_count == 0);
    CHECK(reinterpret_cast<First>(qtable[0x30 / 4])(queue) == 0);
    _control87(_PC_24, _MCW_PC);
    std::vector<Reply> replies;
    for (int arg = first_map; arg < argc; ++arg) {
        std::array<char, 512> filename{};
        CHECK(WideCharToMultiByte(CP_ACP, 0, argv[arg], -1, filename.data(),
                                  static_cast<int>(filename.size()), nullptr, nullptr) > 0);
        replies.push_back(replay(ngi, arealmap, filename.data(), include_links));
    }
    CHECK(reinterpret_cast<Release>(qtable[1])(queue) == 0 && get_queue() == nullptr);
    CHECK(get_net(0) == net_owner);
    reinterpret_cast<Release>(net_table[1])(net_owner);
    CHECK(get_net(0) == nullptr);
    if (!FreeLibrary(arealmap) || !FreeLibrary(world) || !FreeLibrary(net) || !FreeLibrary(ngi)) return 3;
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    for (const auto& reply : replies) {
        if (std::fwrite(reply.fields.data(), sizeof(Word), reply.fields.size(), stdout) != reply.fields.size()) return 5;
        if (std::fwrite(reply.descriptors.data(), sizeof(Word), reply.descriptors.size(), stdout) != reply.descriptors.size()) return 6;
        if (std::fwrite(reply.payload.data(), 1, reply.payload.size(), stdout) != reply.payload.size()) return 7;
        if (!reply.links.empty() &&
            std::fwrite(reply.links.data(), sizeof(Word), reply.links.size(), stdout) != reply.links.size()) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
