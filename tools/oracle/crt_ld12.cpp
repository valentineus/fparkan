// World3D.dll LD12 to IEEE32/64. Build with MSVC x86 /std:c++20 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Encode = Word (__cdecl*)(const BYTE*, void*);
using Ld12 = std::array<BYTE, 12>;
using Reply = std::array<Word, 5>;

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
    const HMODULE library = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!library) { CloseHandle(file); return 3; }
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) {
        FreeLibrary(library); CloseHandle(file); return 4;
    }
    BYTE* world = reinterpret_cast<BYTE*>(library);
    const auto single = reinterpret_cast<Encode>(world + 0x1d4b2);
    const auto dbl = reinterpret_cast<Encode>(world + 0x1d49c);
    bool ok = true;
    for (;;) {
        Ld12 input{};
        const std::size_t count = std::fread(input.data(), 1, input.size(), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != input.size()) { ok = false; break; }
        Reply output{};
        output[0] = single(input.data(), output.data() + 1);
        output[2] = dbl(input.data(), output.data() + 3);
        if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) { ok = false; break; }
    }
    FreeLibrary(library);
    CloseHandle(file);
    return !ok || std::fflush(stdout) ? 5 : 0;
}
