// B3E0 and F100's profile handoff with the stock hero.tbl, m1.tbl and m2.tbl.
// Build with MSVC x86 /std:c++20 /EHsc /O2 /W4 /WX /MT; run in the GOG root.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Create = BYTE* (__stdcall*)(const char*, const char*, void*);
using Bind = void (__stdcall*)(BYTE*, const char*, const char*);
using Event = void (__fastcall*)(BYTE*, Word, Word);
using Snapshot = std::array<Word, 35>;
using Reply = std::array<Snapshot, 9>;

template<class T> static T read(const BYTE* memory, std::size_t offset) {
    T value;
    std::memcpy(&value, memory + offset, sizeof(value));
    return value;
}

template<class T> static void write(BYTE* memory, std::size_t offset, T value) {
    std::memcpy(memory + offset, &value, sizeof(value));
}

static bool probe(BYTE* world, const std::array<Word, 3>& request, Reply& reply) {
    if (request[0] == request[1]) return false;
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    BYTE* const iface_a = create("ignored.man", "hero.tbl", nullptr);
    BYTE* const iface_b = create(nullptr, "HeRo.TbL", nullptr);
    if (!iface_a || !iface_b || iface_a == iface_b) return false;
    BYTE* const a = iface_a - 4;
    BYTE* const b = iface_b - 4;
    const BYTE* const vtable = read<const BYTE*>(a, 0);
    if (vtable != world + 0x20b14 || read<const BYTE*>(b, 0) != vtable ||
        read<const BYTE*>(vtable, 8) != world + 0xec80 ||
        read<const BYTE*>(vtable, 0x0c) != world + 0xb3e0 ||
        read<const BYTE*>(vtable, 0x10) != world + 0xf100) return false;
    const auto bind = reinterpret_cast<Bind>(read<const BYTE*>(vtable, 0x0c));
    const auto event = reinterpret_cast<Event>(read<const BYTE*>(vtable, 8));
    write(a, 0x10, request[0]);
    write(b, 0x10, request[1]);
    write(world, 0x7951a8, Word{1});
    // The F100 prefix can run independently of the active input and clocks.
    write(world, 0x23500, Word{0});
    write(world, 0x79520c, Word{0});
    write(world, 0x795210, Word{0});
    write(world, 0x795214, Word{0});
    BYTE* const profile = world + 0xa5948 + 0xc7a4;
    BYTE* const first_key = profile + 0x28;

    const auto prime = [&](BYTE* owner) {
        for (std::size_t offset : {0x20u, 0x24u, 0x2cu, 0x40u, 0x44u, 0x48u, 0x4cu, 0x50u, 0x54u})
            write(owner, offset, 0xdead'0000u + static_cast<Word>(offset));
        for (std::size_t offset : {0x28u, 0x29u, 0x3du, 0x3eu}) write(owner, offset, BYTE{0xeb});
        for (Word q = 0; q < 3; ++q) write(world, 0x79523c + 4 * q, 0xbeef'0000u + q);
    };
    const auto snapshot = [&](std::size_t step) {
        Word* out = reply[step].data();
        for (const BYTE* owner : {a, b}) {
            for (std::size_t offset : {0x14u, 0x20u, 0x24u, 0x2cu, 0x40u, 0x44u, 0x48u, 0x4cu, 0x50u, 0x54u})
                *out++ = read<Word>(owner, offset);
            *out++ = read<std::uint16_t>(owner, 0x28);
            *out++ = owner[0x3d];
            *out++ = owner[0x3e];
        }
        *out++ = read<Word>(world, 0x795238);
        for (Word p = 0; p < 3; ++p) *out++ = read<Word>(world, 0xa5968 + p * 0xc7a4);
        *out++ = read<Word>(first_key, 0x80);
        *out++ = read<Word>(first_key, 0x84);
        for (Word q = 0; q < 3; ++q) *out++ = read<Word>(world, 0x79523c + 4 * q);
        if (out != reply[step].data() + reply[step].size()) std::abort();
    };

    snapshot(0);
    prime(a);
    bind(a, "m2-is-ignored.man", nullptr);
    snapshot(1);
    bind(a, nullptr, "HeRo.TbL");
    snapshot(2);
    bind(a, nullptr, "");
    snapshot(3);
    prime(b);
    bind(b, nullptr, "m1.tbl");
    snapshot(4);
    prime(a);
    event(a, 1, 1);
    snapshot(5);
    write(first_key, 0x80, Word{1});
    write(first_key, 0x84, request[2]);
    event(b, 1, 1);
    snapshot(6);
    prime(b);
    event(b, 1, 2);
    snapshot(7);
    bind(a, nullptr, "m2.tbl");
    snapshot(8);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    constexpr std::array<BYTE, 32> sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 208896, sha, absolute);
    if (!file) return 2;
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    bool ok = _setmode(_fileno(stdin), _O_BINARY) >= 0 &&
              _setmode(_fileno(stdout), _O_BINARY) >= 0;
    while (ok) {
        std::array<Word, 3> request{};
        const auto count = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(request)) { ok = false; break; }
        const HMODULE module = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
        if (!module) { ok = false; break; }
        Reply reply{};
        ok = probe(reinterpret_cast<BYTE*>(module), request, reply);
        FreeLibrary(module);
        if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
    }
    CloseHandle(file);
    return !ok || std::fflush(stdout) ? 3 : 0;
}
