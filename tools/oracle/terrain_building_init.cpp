// x86 oracle for Terrain.dll +0x379b0 and its +0x1330 vector caller.
// Each case uses a writable local buffer. No game addresses are dereferenced.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word Base = 0x10000;
constexpr std::size_t Words = 0xe8 / 4;
using Request = std::array<Word, 3 + Words>;
using Response = std::array<Word, 1 + Words>;
using Init = Word (__fastcall*)(void*);
using Vector = Word (__stdcall*)(void*, Word, Word, Init);
static_assert(sizeof(void*) == 4 && sizeof(Request) == 244 && sizeof(Response) == 236);

static void check(bool condition) { if (!condition) std::abort(); }
static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe,
        0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96, 0xab, 0x46, 0xda, 0x77, 0x99,
        0xf2, 0x5a, 0x15, 0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad};
    const auto image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 499712, sha));
    if (!image) return 3;
    const auto init = reinterpret_cast<Init>(image + 0x379b0);
    const auto vector = reinterpret_cast<Vector>(image + 0x1330);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    Request request;
    for (;;) {
        const auto size = std::fread(request.data(), 1, sizeof(request), stdin);
        if (size == 0 && std::feof(stdin)) return 0;
        if (size != sizeof(request)) return 4;
        const Word mode = request[0], offset = request[1], count = request[2];
        if (mode > 2 || count > 10 || (mode == 0 && offset > 0xe0) ||
            (mode == 1 && offset > 0xe8 - count * 8)) return 5;
        std::array<Word, Words> memory;
        std::memcpy(memory.data(), request.data() + 3, sizeof(memory));
        auto bytes = reinterpret_cast<BYTE*>(memory.data());
        Word eax;
        if (mode == 0) eax = init(bytes + offset);
        else if (mode == 1) eax = vector(bytes + offset, 8, count, init);
        else {
            eax = vector(bytes + 4, 8, 10, init);
            eax = vector(bytes + 0x78, 8, 10, init);
        }
        const Word start = ptr(memory.data());
        if (eax >= start && eax < start + sizeof(memory)) eax = Base + (eax - start);
        else check(eax == UINT32_MAX);
        Response response;
        response[0] = eax;
        std::memcpy(response.data() + 1, memory.data(), sizeof(memory));
        if (std::fwrite(response.data(), 1, sizeof(response), stdout) != sizeof(response)) return 6;
    }
}
