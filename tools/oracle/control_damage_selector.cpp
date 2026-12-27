// SHA-checked x86 fixture for Control.dll +0x8800 and +0x8810.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr size_t owner_words = 0x670 / 4;
constexpr size_t operations = 8;
constexpr Word owner_token = 0x10000000;
struct Operation { Word write, value; };
struct Request {
    std::array<Word, owner_words> owner;
    Word count;
    std::array<Operation, operations> ops;
};
struct Response {
    std::array<Word, owner_words> owner;
    std::array<Word, operations> eax;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == (owner_words + 1 + 2 * operations) * 4);
static_assert(sizeof(Response) == (owner_words + operations) * 4);

static bool run(BYTE* image, const Request& input, Response& output) {
    if (input.count > operations) return false;
    alignas(16) auto owner = input.owner;
    Word* owner_ptr = owner.data();
    for (Word i = 0; i < input.count; ++i) {
        const auto op = input.ops[i];
        if (op.write > 1) return false;
        BYTE* entry = image + (op.write ? 0x8810 : 0x8800);
        Word result;
        if (op.write) {
            const Word value = op.value;
            __asm {
                push value
                push owner_ptr
                call dword ptr [entry]
                mov result, eax
            }
            if (result != reinterpret_cast<Word>(owner_ptr)) return false;
            result = owner_token;
        } else {
            __asm {
                push owner_ptr
                call dword ptr [entry]
                mov result, eax
            }
        }
        output.eax[i] = result;
    }
    output.owner = owner;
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
        Response output{};
        if (count != sizeof(input) || !run(image, input, output)) return 4;
        if (std::fwrite(&output, sizeof(output), 1, stdout) != 1) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
