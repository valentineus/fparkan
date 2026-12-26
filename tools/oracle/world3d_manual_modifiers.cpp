// World3D.dll 0xf950. Build with MSVC x86, /std:c++20 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>
#include <cwchar>

using Word = std::uint32_t;
template<class T> static T read(const void* base, std::size_t offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(base) + offset, sizeof(value));
    return value;
}
template<class T> static void write(void* base, std::size_t offset, T value) {
    std::memcpy(static_cast<BYTE*>(base) + offset, &value, sizeof(value));
}

constexpr std::size_t sources = 3, rows_per_source = 8, rows = sources * rows_per_source;
constexpr std::size_t modifier_count = 3, links_per_modifier = 6, batches = 4, events = 4;
struct Link { Word source, index; };
struct Modifier { Word code, active, count; std::array<Link, links_per_modifier> links; };
struct Row { Word required, scan, direction, active, stamp; };
struct Event { Word state, code, device; };
struct Batch { Word epoch, count; std::array<Event, events> queue; };
struct Request {
    Word count;
    std::array<Modifier, modifier_count> modifiers;
    std::array<Row, rows> actions;
    std::array<BYTE, 700> keys;
    Word batch_count;
    std::array<Batch, batches> steps;
};
struct Pending { Word active, stamp; };
struct Snapshot { std::array<Word, modifier_count> modifiers; std::array<Pending, rows> actions; };
using Reply = std::array<Snapshot, batches>;
using ActionBytes = std::array<BYTE, 0x88>;
using ProfileBytes = std::array<BYTE, 0xc7a4>;
using Apply = void (__cdecl*)(BYTE*);
static_assert(sizeof(Request) == 4 + modifier_count * (12 + links_per_modifier * 8) +
              rows * 20 + 700 + 4 + batches * (8 + events * 12));
static_assert(sizeof(Reply) == batches * (modifier_count * 4 + rows * 8));

static bool run(BYTE* world, const Request& request, Reply& reply) {
    if (request.count > modifier_count || request.batch_count > batches) return false;
    ProfileBytes profile{};
    std::array<ActionBytes, rows> actions{};
    write(profile.data(), 0x8830, request.count);
    for (std::size_t i = 0; i < request.count; ++i) {
        const auto& modifier = request.modifiers[i];
        if (modifier.count > links_per_modifier) return false;
        write(profile.data(), 0x8834 + 4 * i, modifier.code);
        write(profile.data(), 0x8884 + 4 * i, modifier.active);
        write(profile.data(), 0xc754 + 4 * i, modifier.count);
        for (std::size_t j = 0; j < modifier.count; ++j) {
            const Link link = modifier.links[j];
            if (link.source >= sources || link.index >= rows_per_source) return false;
            BYTE* action = actions[link.source * rows_per_source + link.index].data();
            write(profile.data(), 0x88d4 + 0x320 * i + 4 * j, action);
        }
    }
    for (std::size_t i = 0; i < rows; ++i) {
        const Row row = request.actions[i];
        if (row.scan >= request.keys.size()) return false;
        for (std::size_t j = 0; j < actions[i].size(); ++j)
            actions[i][j] = static_cast<BYTE>((i * 37 + j * 19) & 255);
        write(actions[i].data(), 4, row.required);
        write(actions[i].data(), 0x5c, row.scan);
        write(actions[i].data(), 0x60, row.direction);
        write(actions[i].data(), 0x80, row.active);
        write(actions[i].data(), 0x84, row.stamp);
    }
    const auto apply = reinterpret_cast<Apply>(world + 0xf950);
    for (std::size_t step = 0; step < request.batch_count; ++step) {
        const Batch& batch = request.steps[step];
        if (batch.count > events) return false;
        std::memcpy(world + 0x2a490, request.keys.data(), request.keys.size());
        write(world, 0x795214, batch.count);
        std::memcpy(world + 0x13d5a8, batch.queue.data(), sizeof(batch.queue));
        write(world, 0x32a38, batch.epoch);
        const ProfileBytes before_profile = profile;
        const auto before_actions = actions;
        apply(profile.data());
        if (read<Word>(world, 0x795214) != batch.count || read<Word>(world, 0x32a38) != batch.epoch ||
            std::memcmp(world + 0x2a490, request.keys.data(), request.keys.size()) ||
            std::memcmp(world + 0x13d5a8, batch.queue.data(), sizeof(batch.queue))) return false;
        auto checked_profile = profile;
        for (std::size_t i = 0; i < modifier_count; ++i) {
            reply[step].modifiers[i] = read<Word>(profile.data(), 0x8884 + 4 * i);
            write(checked_profile.data(), 0x8884 + 4 * i, read<Word>(before_profile.data(), 0x8884 + 4 * i));
        }
        if (checked_profile != before_profile) return false;
        for (std::size_t i = 0; i < rows; ++i) {
            reply[step].actions[i] = {read<Word>(actions[i].data(), 0x80), read<Word>(actions[i].data(), 0x84)};
            auto checked = actions[i];
            std::memcpy(checked.data() + 0x80, before_actions[i].data() + 0x80, 8);
            if (checked != before_actions[i]) return false;
        }
    }
    return true;
}

// Capture actual prepared TBL references and the real queued input before each
// call. The normalized request contains only fields of the six authored rows.
static bool stock(BYTE* world) {
    using Create = BYTE* (__stdcall*)(const char*, const char*, void*);
    using Update = void (__stdcall*)(UINT, WPARAM, LPARAM);
    using Clear = void (__stdcall*)();
    constexpr std::array<const char*, 3> man{"hero.man", "table_1.man", "table_2.man"};
    constexpr std::array<const char*, 3> tbl{"hero.tbl", "m1.tbl", "m2.tbl"};
    constexpr std::array<Word, 6> order{2, 3, 4, 5, 0, 1};
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const auto update = reinterpret_cast<Update>(world + 0x10e90);
    const auto clear = reinterpret_cast<Clear>(world + 0x11200);
    const auto apply = reinterpret_cast<Apply>(world + 0xf950);
    for (Word id = 0; id < man.size(); ++id) {
        BYTE* iface = create(man[id], tbl[id], nullptr);
        if (!iface || read<Word>(iface - 4, 0x14) != id) return false;
        BYTE* profile = world + 0xa5948 + id * 0xc7a4;
        if (read<Word>(profile, 0x8830) != 1 || read<Word>(profile, 0x8834) != 0x2a ||
            read<Word>(profile, 0xc754) != order.size() || read<Word>(profile, 0x4428) != rows_per_source) return false;
        BYTE* first = profile + 0x442c;
        for (std::size_t i = 0; i < order.size(); ++i)
            if (read<BYTE*>(profile, 0x88d4 + 4 * i) != first + 0x88 * order[i]) return false;
        clear();
        update(WM_RBUTTONDOWN, 0, 0);
        clear();
        write(world, 0x2a490 + 0x1fe, BYTE{1});
        write(first, 0x80, Word{1});
        write(first, 0x84, Word{11});
        const auto key = [&](bool down) {
            update(down ? WM_KEYDOWN : WM_KEYUP, VK_SHIFT, down ? 0x2a0001 : static_cast<LPARAM>(0xc02a0001u));
        };
        const auto capture = [&](Word epoch) {
            write(world, 0x32a38, epoch);
            Request request{};
            request.count = 1;
            auto& mod = request.modifiers[0];
            mod.code = read<Word>(profile, 0x8834);
            mod.active = read<Word>(profile, 0x8884);
            mod.count = static_cast<Word>(order.size());
            for (std::size_t i = 0; i < order.size(); ++i) mod.links[i] = {1, order[i]};
            for (std::size_t i = 0; i < rows_per_source; ++i) {
                const BYTE* row = first + 0x88 * i;
                request.actions[rows_per_source + i] = {read<Word>(row, 4), read<Word>(row, 0x5c),
                    read<Word>(row, 0x60), read<Word>(row, 0x80), read<Word>(row, 0x84)};
            }
            std::memcpy(request.keys.data(), world + 0x2a490, request.keys.size());
            request.batch_count = 1;
            request.steps[0].epoch = epoch;
            const Word count = read<Word>(world, 0x795214);
            if (count > events) return false;
            request.steps[0].count = count;
            std::memcpy(request.steps[0].queue.data(), world + 0x13d5a8, count * sizeof(Event));
            apply(profile);
            Reply reply{};
            reply[0].modifiers[0] = read<Word>(profile, 0x8884);
            for (std::size_t i = 0; i < rows_per_source; ++i) {
                const BYTE* row = first + 0x88 * i;
                reply[0].actions[rows_per_source + i] = {read<Word>(row, 0x80), read<Word>(row, 0x84)};
            }
            return std::fwrite(&request, sizeof(request), 1, stdout) == 1 &&
                   std::fwrite(&reply, sizeof(reply), 1, stdout) == 1;
        };
        key(true);
        if (!capture(101) || !capture(202)) return false;
        clear(); key(false);
        if (!capture(202)) return false;
        clear(); key(true); key(false);
        if (!capture(303)) return false;
        update(WM_RBUTTONUP, 0, 0);
        write(world, 0x2a490 + 0x1fe, BYTE{0});
        clear();
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    const bool stock_mode = argc == 3 && std::wcscmp(argv[2], L"--stock") == 0;
    if (argc != 2 && !stock_mode) return 1;
    constexpr std::array<BYTE, 32> sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 208896, sha, absolute);
    if (!file) return 2;
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    const HMODULE module = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) { CloseHandle(file); return 3; }
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    BYTE* world = reinterpret_cast<BYTE*>(module);
    bool ok = true;
    if (stock_mode) {
        ok = stock(world);
    } else {
        for (;;) {
            Request request{};
            const std::size_t count = std::fread(&request, 1, sizeof(request), stdin);
            if (!count && std::feof(stdin)) break;
            Reply reply{};
            if (count != sizeof(request) || !run(world, request, reply) ||
                std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) { ok = false; break; }
        }
    }
    FreeLibrary(module);
    CloseHandle(file);
    return ok ? 0 : 4;
}
