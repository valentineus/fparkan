// Control.dll +0x143e0. Build x86 with /std:c++17 /EHsc /W4 /WX /O2 /MT.
// Each four-byte request selects two successive pairs of pointer arguments.
// The reply contains both register pairs and complete normalized owner images.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned owner_bytes = 0x1c0;
struct Frame {
    Word eax, edx;
    std::array<BYTE, owner_bytes> owner;
};
static_assert(sizeof(Frame) == owner_bytes + 8);

static Word token(Word pointer, const std::array<Word, 2>& profile) {
    if (!pointer) return 0;
    if (pointer == reinterpret_cast<Word>(&profile[0])) return 1;
    if (pointer == reinterpret_cast<Word>(&profile[1])) return 2;
    return 0xffffffffu;
}

static bool run(void* entry, const BYTE (&request)[4], std::array<Frame, 2>& frames) {
    std::array<Word, 2> profile{};
    const Word pointers[] = {0, reinterpret_cast<Word>(&profile[0]),
                            reinterpret_cast<Word>(&profile[1])};
    std::array<Word, owner_bytes / 4> owner{};
    auto* bytes = reinterpret_cast<BYTE*>(owner.data());
    for (unsigned i = 0; i < owner_bytes; ++i) bytes[i] = static_cast<BYTE>(i * 73 + 0xa5);
    for (unsigned step = 0; step < 2; ++step) {
        const BYTE first = request[step * 2], second = request[step * 2 + 1];
        if (first > 2 || second > 2) return false;
        const Word a = pointers[first], b = pointers[second];
        Word* address = owner.data();
        Word result_eax, result_edx;
        __asm {
            mov ecx, address
            push b
            push a
            call dword ptr [entry]
            mov result_eax, eax
            mov result_edx, edx
        }
        auto& frame = frames[step];
        frame.eax = token(result_eax, profile);
        frame.edx = token(result_edx, profile);
        std::memcpy(frame.owner.data(), owner.data(), owner_bytes);
        const Word base = token(owner[0x1ac / 4], profile);
        const Word active = token(owner[0x1b0 / 4], profile);
        if (frame.eax == 0xffffffffu || frame.edx == 0xffffffffu ||
            base == 0xffffffffu || active == 0xffffffffu) return false;
        std::memcpy(frame.owner.data() + 0x1ac, &base, 4);
        std::memcpy(frame.owner.data() + 0x1b0, &active, 4);
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    void* entry = reinterpret_cast<BYTE*>(module) + 0x143e0;
    for (;;) {
        BYTE request[4];
        const auto size = std::fread(request, 1, sizeof(request), stdin);
        if (!size && std::feof(stdin)) break;
        std::array<Frame, 2> frames{};
        if (size != sizeof(request) || !run(entry, request, frames) ||
            std::fwrite(frames.data(), sizeof(Frame), frames.size(), stdout) != frames.size()) return 4;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 5 : 0;
}
