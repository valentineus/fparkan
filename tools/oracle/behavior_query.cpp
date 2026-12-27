// Behavior.dll +56d0/+5700, with a controlled outer query.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Query = Word (__fastcall*)(Word, Word, Word*);
static Word outer, target, selector, status, mode, calls;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static Word __fastcall query_outer(Word self, Word iid, Word* out) {
    if (self != outer || iid != selector || *out != 0xa5a5a5a5) std::abort();
    ++calls;
    if (mode == 1) *out = 0;
    if (mode == 2) *out = target;
    return status;
}

static Word identity(Word out, Word owner) {
    if (out == 0) return 0;
    if (out == owner) return 1;
    if (out == owner + 4) return 2;
    if (out == owner + 8) return 3;
    if (out == target) return 4;
    if (out == 0xa5a5a5a5) return 5;
    std::abort();
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99};
    HMODULE image = map_gog_image(argv[1], 446464, sha);
    if (!image) return 3;
    auto query = reinterpret_cast<Query>(reinterpret_cast<BYTE*>(image) + 0x56d0);
    std::array<Word, 0x5c / 4> owner{};
    Word outer_table = ptr(reinterpret_cast<const void*>(query_outer));
    Word outer_object = ptr(&outer_table);
    outer = ptr(&outer_object);
    target = ptr(&target);
    owner[0xc / 4] = ptr(reinterpret_cast<BYTE*>(image) + 0x59204);
    for (Word i = 0; i <= 0x29; ++i) {
        selector = i == 0x28 ? 0x303 : i == 0x29 ? 0xffffffff : i;
        for (Word has_outer = 0; has_outer < 2; ++has_outer) {
            owner[0x58 / 4] = has_outer ? outer : 0;
            const auto before = owner;
            for (mode = 0; mode < 3; ++mode) {
                for (Word s : {0u, 1u, 0x80000001u}) {
                    status = s; calls = 0;
                    Word out = 0xa5a5a5a5;
                    Word eax = query(ptr(owner.data()), selector, &out);
                    if (owner != before) std::abort();
                    std::printf("%08x %u %u %08x %08x %u %u\n", selector, has_outer,
                                mode, s, eax, identity(out, ptr(owner.data())), calls);
                }
            }
        }
    }
    return FreeLibrary(image) ? 0 : 4;
}
