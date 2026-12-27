// Compare initialized System globals after the native DLL's static constructors.
// Build in an x86 MSVC tools prompt with /std:c++17 /EHsc /O2 /W4 /WX /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static BYTE* image;
static Word stream;
static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool condition) { if (!condition) std::abort(); }
static void output(Word rva, unsigned bytes) {
    const BYTE* p = image + rva;
    for (unsigned i = 0; i < bytes; i += 4) {
        Word value;
        std::memcpy(&value, p + i, 4);
        if (value == stream) value = 0x09ff0000;
        else if (value >= address(image) && value < address(image) + 0x4a000)
            value = 0x10000000 + (value - address(image));
        check(std::fwrite(&value, 4, 1, stdout) == 1);
    }
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,
        0x19,0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<BYTE*>(module);
    std::memcpy(&stream, image + 0x43424, 4);
    check(stream && stream != address(image + 0x43420));
    Word owner;
    std::memcpy(&owner, reinterpret_cast<const void*>(stream + 0x130), 4);
    check(owner == address(image + 0x43420));
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    output(0x3ff84, 4);
    output(0x3ffcc, 4);
    output(0x42d7c, 0x18);
    output(0x42fc8, 0x30);
    output(0x42ff8, 12 * 0x58);
    output(0x43420, 0x130);
    // The stream is allocated separately and owns a back-pointer to the logger.
    const Word saved_base = address(image);
    const BYTE* ptr = reinterpret_cast<const BYTE*>(stream);
    for (unsigned i = 0; i < 0x134; i += 4) {
        Word value;
        std::memcpy(&value, ptr + i, 4);
        if (value == stream) value = 0x09ff0000;
        else if (value >= saved_base && value < saved_base + 0x4a000)
            value = 0x10000000 + (value - saved_base);
        check(std::fwrite(&value, 4, 1, stdout) == 1);
    }
    return FreeLibrary(module) ? 0 : 6;
}
