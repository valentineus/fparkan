// SHA-checked x86 fixture for the local Control +0x76f0 interface query.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Request { Word selector, field_38, initial, null_owner; };
struct Response { Word status, output; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 16 && sizeof(Response) == 8);

static bool returns_local_interface(Word selector) {
    return selector == 0 || selector == 0xa || selector == 0x16 ||
        selector == 0x26 || selector == 0x202 || selector == 0x204;
}

static bool run(BYTE* image, const Request& in, Response& out) {
    if (in.null_owner > 1) return false;
    if (in.null_owner && !returns_local_interface(in.selector)) return false;
    alignas(16) std::array<BYTE, 0x50> owner;
    owner.fill(0xa5);
    std::memcpy(owner.data() + 0x4c, &in.field_38, 4);
    const auto expected = owner;
    const Word base = reinterpret_cast<Word>(owner.data());
    const Word receiver = in.null_owner ? 0x14 : base + 0x14;
    Word output = in.initial;
    Word* output_ptr = &output;
    const Word selector = in.selector;
    BYTE* entry = image + 0x76f0;
    Word status;
    __asm {
        push output_ptr
        mov ecx, receiver
        mov edx, selector
        call dword ptr [entry]
        mov status, eax
    }
    if (owner != expected || status > 1) return false;
    // Normalize only pointers into this fixture's owner to the Rust address map.
    if (!in.null_owner && returns_local_interface(in.selector) &&
        output >= base && output <= base + 0x14) output = 0x10000000 + (output - base);
    out = {status, output};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    Request input{};
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        Response result{};
        if (count != sizeof(input) || !run(image, input, result)) return 4;
        if (std::fwrite(&result, sizeof(result), 1, stdout) != 1) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
