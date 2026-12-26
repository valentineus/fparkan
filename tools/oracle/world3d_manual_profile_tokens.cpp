// World3D.dll profile token leaves. MSVC x86, /std:c++20 /EHsc /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Lookup = Word (__cdecl*)(const char*);
using Keyboard = Word (__stdcall*)(const char*);
using Joystick = Word (__stdcall*)(const char*);

struct Request {
    Word kind, length;
    std::array<BYTE, 128> bytes;
};
static_assert(sizeof(Request) == 136);

static bool run(BYTE* world, const Request& request, Word& result) {
    if (request.length > request.bytes.size()) return false;
    std::array<char, 129> text{};
    std::memcpy(text.data(), request.bytes.data(), request.length);
    switch (request.kind) {
        case 0: result = reinterpret_cast<Lookup>(world + 0xc130)(text.data()); break;
        case 1: result = reinterpret_cast<Lookup>(world + 0xd7b0)(text.data()); break;
        case 2: result = reinterpret_cast<Lookup>(world + 0xd600)(text.data()); break;
        case 3: result = reinterpret_cast<Keyboard>(world + 0xc280)(text.data()); break;
        case 4: result = reinterpret_cast<Joystick>(world + 0xcdb0)(text.data()); break;
        default: return false;
    }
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
    const HMODULE library = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!library) { CloseHandle(file); return 3; }
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) {
        FreeLibrary(library); CloseHandle(file); return 4;
    }
    bool ok = true;
    for (;;) {
        Request request{};
        const std::size_t count = std::fread(&request, 1, sizeof(request), stdin);
        if (!count && std::feof(stdin)) break;
        Word result{};
        if (count != sizeof(request) || !run(reinterpret_cast<BYTE*>(library), request, result) ||
            std::fwrite(&result, sizeof(result), 1, stdout) != 1) { ok = false; break; }
    }
    FreeLibrary(library);
    CloseHandle(file);
    return !ok || std::fflush(stdout) ? 5 : 0;
}
