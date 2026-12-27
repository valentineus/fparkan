// Control.dll RVA 0x21990. Build with the x86 MSVC tools and /std:c++17 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 21>;
using Response = std::array<Word, 20>;
static_assert(sizeof(void*) == 4);

static Response run(void* entry, const Request& request) {
    std::array<Word, 18> device{};
    for (unsigned i = 0; i < device.size(); ++i) device[i] = request[i];
    Word* address = device.data();
    const Word owner = request[18], secondary = request[19], value = request[20];
    Word eax_result, edx_result;
    __asm {
        mov ecx, address
        push value
        push secondary
        push owner
        call dword ptr [entry]
        mov eax_result, eax
        mov edx_result, edx
    }
    Response out{};
    out[0] = eax_result;
    out[1] = edx_result;
    for (unsigned i = 0; i < device.size(); ++i) out[i + 2] = device[i];
    return out;
}

int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    void* entry = reinterpret_cast<BYTE*>(module) + 0x21990;
    for (;;) {
        Request request{};
        const auto count = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(request)) return 4;
        const auto out = run(entry, request);
        if (std::fwrite(out.data(), sizeof(out), 1, stdout) != 1) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
