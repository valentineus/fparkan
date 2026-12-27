// Behavior.dll +0x20230 and +0xe5b0, using the DLL's real vector tables.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == sizeof(Word));
static BYTE* image;
static void check(bool value) { if (!value) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void store(BYTE* p, Word value) { std::memcpy(p, &value, 4); }

static void run(const Word* q) {
    const Word op = q[0], offset = q[1], seed = q[2];
    check(op < 2 && offset <= 32 && q[4] < 2 && q[5] < 2);
    alignas(16) std::array<BYTE, 64> object;
    for (Word i = 0; i < 16; ++i) store(object.data() + i * 4, seed ^ (i * 0x9e3779b9u));
    BYTE* receiver = object.data() + offset;
    const Word tables[] = {ptr(image + 0x59674), ptr(image + 0x59618)};
    Word result;
    if (op == 0) {
        void* target = image + 0x20230;
        const Word eax_input = q[3];
        __asm {
            mov eax, eax_input
            mov ecx, receiver
            call target
            mov result, eax
        }
    } else {
        store(receiver + 4, tables[q[4]]);
        store(receiver + 0x18, tables[q[5]]);
        using Pair = Word (__thiscall*)(void*);
        result = reinterpret_cast<Pair>(image + 0xe5b0)(receiver);
        check(result == tables[q[4]]);
        result = 0x10000000u + result - ptr(image);
        store(receiver + 4, 0x10000000u + tables[q[4]] - ptr(image));
        store(receiver + 0x18, 0x10000000u + tables[q[5]] - ptr(image));
    }
    check(std::fwrite(&result, 4, 1, stdout) == 1);
    check(std::fwrite(object.data(), 1, object.size(), stdout) == object.size());
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99};
    HMODULE module = map_gog_image(argv[1], 446464, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    Word request[6];
    while (std::fread(request, 4, 6, stdin) == 6) run(request);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
