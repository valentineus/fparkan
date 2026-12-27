// Standalone x86 oracle for the shared CRT _dosmaperr.
// Usage: dosmaperr.exe <absolute DLL path> terrain|ngi32
// Input: error, initial errno, initial _doserrno. Output: EAX, errno, _doserrno.
#include "gog_image.h"
#include <fcntl.h>
#include <io.h>
#include <cstdint>
#include <cstdio>
#include <cwchar>

using Word = std::uint32_t;
struct Input { Word error, errno_value, doserrno_value; };
struct Output { Word eax, errno_value, doserrno_value; };
static_assert(sizeof(Input) == 12 && sizeof(Output) == 12, "wire format");

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || _setmode(_fileno(stdin), _O_BINARY) == -1 ||
        _setmode(_fileno(stdout), _O_BINARY) == -1) return 2;
    const bool terrain = std::wcscmp(argv[2], L"terrain") == 0;
    if (!terrain && std::wcscmp(argv[2], L"ngi32") != 0) return 3;
    constexpr std::array<BYTE, 32> terrain_sha = {
        0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,0x96,
        0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad
    };
    constexpr std::array<BYTE, 32> ngi_sha = {
        0xba,0xb9,0x84,0x0d,0x94,0xf4,0xe4,0xe7,0x4f,0xfc,0x26,0x67,0x77,0x24,0xfa,0x89,
        0x6c,0xf4,0x82,0x38,0x45,0x50,0x4d,0x09,0xa9,0xe0,0x25,0xf8,0x00,0x16,0xed,0xf5
    };
    const HMODULE module = map_gog_image(argv[1], terrain ? 499712 : 253952,
                                         terrain ? terrain_sha : ngi_sha);
    if (!module) return 4;
    const Word base = reinterpret_cast<Word>(module);
    const Word entry_rva = terrain ? 0x6004f : 0x2cbc2;
    const Word errno_rva = terrain ? 0x73b9c : 0x3e0d4;
    const Word end_rva = terrain ? 0x713a8 : 0x39428;
    auto* errno_cell = reinterpret_cast<Word*>(base + errno_rva);
    auto* doserrno_cell = errno_cell + 1;
    const Word saved_errno = *errno_cell, saved_doserrno = *doserrno_cell;
    using Entry = Word (__cdecl *)(Word);
    const auto entry = reinterpret_cast<Entry>(base + entry_rva);
    Input input{};
    int status = 0;
    while (true) {
        const size_t count = std::fread(&input, 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(input)) { status = 5; break; }
        *errno_cell = input.errno_value;
        *doserrno_cell = input.doserrno_value;
        const Word eax = entry(input.error);
        // Only the table-end address is a pointer in EAX.
        const Word normalized = eax == base + end_rva ? 0x10000000 + end_rva : eax;
        const Output output = {normalized, *errno_cell, *doserrno_cell};
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) {
            status = 6;
            break;
        }
    }
    *errno_cell = saved_errno;
    *doserrno_cell = saved_doserrno;
    if (std::fflush(stdout) != 0) status = 7;
    if (!FreeLibrary(module)) status = 8;
    return status;
}
