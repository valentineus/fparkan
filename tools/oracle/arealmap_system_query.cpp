// ArealMap.dll 0x20c60, standalone x86 fixture. The secondary interface is
// always owner + 8, with its real secondary table. The output is separate.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Owner {
    Word before;
    std::array<Word, 0x2ac / 4> words;
    Word after;
};
struct Request {
    Word id, before, out, after;
    Owner owner;
};
struct Reply {
    Word eax, before, out, after;
    Owner owner;
};
static_assert(sizeof(void*) == 4 && sizeof(Owner) == 0x2ac + 8);
static_assert(sizeof(Request) == 708 && sizeof(Reply) == 708);
static constexpr Word OwnerAddress = 0x20000;
static constexpr Word SecondaryTable = 0x100397f8;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static bool run(BYTE* image, const Request& request, Reply& reply) {
    Owner owner = request.owner;
    if (owner.words[2] != SecondaryTable) return false;
    owner.words[2] = ptr(image + 0x397f8);
    const Word table = owner.words[2];
    const Word entry = *reinterpret_cast<const Word*>(table);
    if (entry != ptr(image + 0x20c60)) return false;
    std::array<Word, 3> output = {request.before, request.out, request.after};
    using Query = Word(__fastcall*)(Word, Word, Word*);
    reply.eax = reinterpret_cast<Query>(entry)(ptr(&owner.words[2]), request.id, &output[1]);
    Word value = output[1];
    if (value == ptr(owner.words.data())) {
        value = OwnerAddress;
    } else if (value == ptr(owner.words.data()) + 4) {
        value = OwnerAddress + 4;
    } else if (value != 0) {
        return false;
    }
    reply.before = output[0];
    reply.out = value;
    reply.after = output[2];
    if (owner.words[2] != table) return false;
    owner.words[2] = SecondaryTable;
    reply.owner = owner;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xa2, 0x5f, 0x92, 0x54, 0xeb, 0xb3, 0x39, 0xd7, 0x0e, 0x2e, 0x07, 0xc8, 0x12, 0x19, 0x50,
        0x19, 0x1e, 0x95, 0x84, 0xca, 0x08, 0x58, 0xd8, 0xe9, 0xc2, 0xe2, 0xb6, 0xc6, 0x71, 0xed,
        0xf6, 0xea};
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 294912, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        Request request;
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(request)) return 4;
        Reply reply;
        if (!run(image, request, reply)) return 5;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 6;
    }
    if (std::fflush(stdout)) return 7;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
