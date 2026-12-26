// World3D.dll CRT decimal leaves. Build with MSVC x86 /std:c++20 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Coefficient = void (__cdecl*)(const BYTE*, std::uint32_t, BYTE*);
using Scale = void (__cdecl*)(BYTE*, std::int32_t, std::uint32_t);
using Multiply = void (__cdecl*)(BYTE*, const BYTE*);
using Parse = std::uint32_t (__cdecl*)(BYTE*, const char**, const char*, std::uint32_t,
                                     std::int32_t, std::int32_t, std::uint32_t);

// Mode p takes five DWORDs (four options and the input size) and 128 bytes.
// The reply contains the guarded LD12, native return code and input offset.
static bool run_parse(BYTE* world) {
    constexpr std::size_t capacity = 128;
    const auto parse = reinterpret_cast<Parse>(world + 0x1ecc9);
    for (;;) {
        std::array<std::uint32_t, 5> header{};
        const auto read = std::fread(header.data(), 1, sizeof(header), stdin);
        if (!read && std::feof(stdin)) return std::fflush(stdout) == 0;
        if (read != sizeof(header) || header[4] > capacity) return false;
        std::array<char, capacity + 1> input{};
        if (std::fread(input.data(), 1, capacity, stdin) != capacity) return false;
        input[header[4]] = 0;
        std::array<BYTE, 24> reply{};
        reply.fill(0xcc);
        const char* end = nullptr;
        const auto status = parse(reply.data() + 2, &end, input.data(), header[0],
            static_cast<std::int32_t>(header[1]), static_cast<std::int32_t>(header[2]), header[3]);
        if (end < input.data() || end > input.data() + header[4]) return false;
        const auto offset = static_cast<std::uint32_t>(end - input.data());
        std::memcpy(reply.data() + 16, &status, sizeof(status));
        std::memcpy(reply.data() + 20, &offset, sizeof(offset));
        if (std::fwrite(reply.data(), 1, reply.size(), stdout) != reply.size()) return false;
    }
}

static bool run(BYTE* world, char mode) {
    const auto coefficient = reinterpret_cast<Coefficient>(world + 0x1ec02);
    const auto scale = reinterpret_cast<Scale>(world + 0x1fa0e);
    const auto multiply = reinterpret_cast<Multiply>(world + 0x1f7ee);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return false;
    if (mode == 'p') return run_parse(world);
    const std::size_t size = mode == 'c' ? 25 : mode == 's' ? 20 : 24;
    std::array<BYTE, 25> packet{};
    for (;;) {
        const std::size_t count = std::fread(packet.data(), 1, size, stdin);
        if (!count && std::feof(stdin)) break;
        if (count != size) return false;
        std::array<BYTE, 16> out{};
        out.fill(0xcc);
        if (mode == 'c') {
            const std::uint32_t digits = packet[0];
            if (!digits || digits > 24 || !packet[1]) return false;
            for (std::uint32_t i = 1; i < digits; ++i)
                if (packet[i] > 9) return false;
            if (packet[digits] > 10) return false;
            coefficient(packet.data() + 1, digits, out.data() + 2);
        } else {
            std::memcpy(out.data() + 2, packet.data(), 12);
            if (mode == 's') {
                std::int32_t exponent;
                std::uint32_t control;
                std::memcpy(&exponent, packet.data() + 12, 4);
                std::memcpy(&control, packet.data() + 16, 4);
                if (exponent < -5200 || exponent > 5200) return false;
                scale(out.data() + 2, exponent, control);
            } else {
                multiply(out.data() + 2, packet.data() + 12);
            }
        }
        if (std::fwrite(out.data(), 1, out.size(), stdout) != out.size()) return false;
    }
    return std::fflush(stdout) == 0;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || (argv[2][0] != L'c' && argv[2][0] != L's' && argv[2][0] != L'm' && argv[2][0] != L'p') ||
        argv[2][1]) return 1;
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
    const bool good = run(reinterpret_cast<BYTE*>(module), static_cast<char>(argv[2][0]));
    FreeLibrary(module);
    CloseHandle(file);
    return good ? 0 : 4;
}
