// x86 oracle for Terrain.dll +0x32490. Only the allocator and constructor
// calls are redirected. The wrapper executes the original instructions.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 6>;
using Response = std::array<Word, 8>;
static_assert(sizeof(void*) == 4 && sizeof(Request) == 24 && sizeof(Response) == 32);

static BYTE* image;
static Request request;
static Response response;

static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }
static void check(bool condition) { if (!condition) std::abort(); }

__declspec(noinline) static Word __cdecl allocate(Word size) {
    check(ptr(_ReturnAddress()) == ptr(image + 0x3249a));
    check(response[1] == 0);
    response[1] = 1;
    response[2] = size;
    return request[0];
}

__declspec(noinline) static Word __fastcall construct(Word self, Word, Word a, Word b,
                                                     Word c, Word d) {
    check(ptr(_ReturnAddress()) == ptr(image + 0x324bc));
    check(response[1] == 1);
    response[1] = 2;
    response[3] = self;
    response[4] = a;
    response[5] = b;
    response[6] = c;
    response[7] = d;
    return request[1];
}

static void redirect_call(Word rva, Word original, const void* replacement) {
    BYTE* call = image + rva;
    check(call[0] == 0xe8);
    Word displacement;
    std::memcpy(&displacement, call + 1, sizeof(displacement));
    check(ptr(call + 5) + displacement == ptr(image + original));
    const Word next = ptr(replacement) - ptr(call + 5);
    DWORD old_protection, ignored;
    check(VirtualProtect(call, 5, PAGE_EXECUTE_READWRITE, &old_protection) != 0);
    std::memcpy(call + 1, &next, sizeof(next));
    check(FlushInstructionCache(GetCurrentProcess(), call, 5) != 0);
    check(VirtualProtect(call, 5, old_protection, &ignored) != 0);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe,
        0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96, 0xab, 0x46, 0xda, 0x77, 0x99,
        0xf2, 0x5a, 0x15, 0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 499712, sha));
    if (!image) return 3;
    redirect_call(0x32495, 0x57f14, reinterpret_cast<const void*>(allocate));
    redirect_call(0x324b7, 0x324d0, reinterpret_cast<const void*>(construct));
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    using Load = Word (__stdcall*)(Word, Word, Word, Word);
    const auto load = reinterpret_cast<Load>(image + 0x32490);
    for (;;) {
        const auto count = std::fread(request.data(), 1, sizeof(request), stdin);
        if (count == 0 && std::feof(stdin)) return 0;
        if (count != sizeof(request)) return 4;
        response = {};
        response[0] = load(request[2], request[3], request[4], request[5]);
        if (std::fwrite(response.data(), 1, sizeof(response), stdout) != sizeof(response)) return 5;
    }
}
