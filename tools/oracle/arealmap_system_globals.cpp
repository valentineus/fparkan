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
static std::array<Word, 0x130 / 4> scratch_logger;
static std::array<Word, 0x134 / 4> scratch_stream;
static unsigned allocation_calls;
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

static void* __cdecl scratch_allocate(size_t bytes) {
    check(bytes == 0x134 && ++allocation_calls == 1);
    return scratch_stream.data();
}

// Run the actual logger constructor with a known allocator result. The native
// stream constructor leaves most bytes untouched, so the CRT's initial heap
// contents cannot serve as a reproducible expected value.
static void controlled_streams() {
    BYTE* call = image + 0x2caf8;
    std::array<BYTE, 5> original{};
    std::memcpy(original.data(), call, original.size());
    check(original[0] == 0xe8);
    Word relative;
    std::memcpy(&relative, original.data() + 1, 4);
    check(address(call + 5) + relative == address(image + 0x2e244));
    DWORD old{}, ignored{};
    check(VirtualProtect(call, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    const Word displacement = address(reinterpret_cast<const void*>(&scratch_allocate)) - address(call + 5);
    std::memcpy(call + 1, &displacement, 4);
    check(FlushInstructionCache(GetCurrentProcess(), call, 5) != 0);
    check(VirtualProtect(call, 5, old, &ignored) != 0);

    using LoggerConstruct = Word(__thiscall*)(Word*);
    const auto construct = reinterpret_cast<LoggerConstruct>(image + 0x2caa0);
    for (Word fill : {0u, 0xa5a5a5a5u}) {
        scratch_logger.fill(0);
        scratch_stream.fill(fill);
        allocation_calls = 0;
        check(construct(scratch_logger.data()) == address(scratch_logger.data()));
        check(allocation_calls == 1 && scratch_logger[1] == address(scratch_stream.data()));
        check(scratch_stream[0x130 / 4] == address(scratch_logger.data()));
        for (Word value : scratch_stream) {
            if (value == address(scratch_logger.data())) value = 0x10043420;
            else if (value >= address(image) && value < address(image) + 0x4a000)
                value = 0x10000000 + (value - address(image));
            check(std::fwrite(&value, 4, 1, stdout) == 1);
        }
    }
    check(VirtualProtect(call, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(call, original.data(), original.size());
    check(FlushInstructionCache(GetCurrentProcess(), call, 5) != 0);
    check(VirtualProtect(call, 5, old, &ignored) != 0);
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
    controlled_streams();
    return FreeLibrary(module) ? 0 : 6;
}
