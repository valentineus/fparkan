// World3D.dll _input profile conversions. Build with 32-bit MSVC
// /std:c++20 /EHsc /O2 /W4 /WX /MT. Pass the absolute GOG World3D.dll path.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr std::size_t capacity = 416;

// The read-only string-backed FILE shape used by World3D+0x1765f.
struct StringFile {
    char* current;
    std::int32_t available;
    char* base;
    std::int32_t flags;
    std::array<Word, 4> unused{};
};
static_assert(sizeof(StringFile) == 32);
using Input = std::int32_t (__cdecl*)(StringFile*, const char*, void* const*);

struct Request {
    Word conversion;
    Word size;
    std::array<char, capacity> input;
};
static_assert(sizeof(Request) == 424);

struct Reply {
    std::int32_t assigned;
    Word consumed;
    std::array<BYTE, capacity + 8> guarded_destination;
};
static_assert(sizeof(Reply) == 432);

static bool scan(Input input, Request& request, Reply& reply) {
    constexpr std::array<const char*, 3> format{"%s", "%d", "%f"};
    if (request.conversion >= format.size() || request.size > request.input.size()) return false;
    StringFile file{request.input.data(), static_cast<std::int32_t>(request.size),
                    request.input.data(), 0x49};
    reply.guarded_destination.fill(0xcc);
    void* const args[]{reply.guarded_destination.data() + 4};
    reply.assigned = input(&file, format[request.conversion], args);
    if (file.current < file.base || file.current > file.base + request.size) return false;
    reply.consumed = static_cast<Word>(file.current - file.base);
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
    const HMODULE module = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) { CloseHandle(file); return 3; }
    const auto input = reinterpret_cast<Input>(reinterpret_cast<const BYTE*>(module) + 0x1bc61);
    bool ok = _setmode(_fileno(stdin), _O_BINARY) >= 0 &&
              _setmode(_fileno(stdout), _O_BINARY) >= 0;
    while (ok) {
        Request request{};
        const auto count = std::fread(&request, 1, sizeof(request), stdin);
        if (!count && std::feof(stdin)) break;
        Reply reply{};
        ok = count == sizeof(request) && scan(input, request, reply) &&
             std::fwrite(&reply, 1, sizeof(reply), stdout) == sizeof(reply);
    }
    FreeLibrary(module);
    CloseHandle(file);
    return !ok || std::fflush(stdout) ? 4 : 0;
}
