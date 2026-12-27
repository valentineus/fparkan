// Behavior.dll +2f40. Control only the allocator and the +3600 boundary.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static constexpr Word object_words = 0xc3c / 4, logger_words = 0x140 / 4;
static BYTE* image;
static Word objects[2][object_words], tables[2][26], log_table[7];
static Word mode, event_count, events[20];
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool value) { if (!value) std::abort(); }
static Word normalized(Word value) {
    for (Word i = 0; i < 2; ++i) {
        const Word start = ptr(objects[i]);
        if (value >= start && value - start < sizeof(objects[i]))
            return 0x5000 + i * 0x1000 + value - start;
        if (value == ptr(tables[i])) return 0x9000 + i * 0x100;
    }
    if (value == ptr(log_table)) return 0x9200;
    const Word base = ptr(image);
    if (value >= base && value - base < 0x70000) return 0x10000000 + value - base;
    return value;
}
static void event(Word kind, Word a, Word b = 0, Word c = 0, Word d = 0) {
    check(event_count < 4);
    Word* at = events + event_count++ * 5;
    at[0] = kind; at[1] = a; at[2] = b; at[3] = c; at[4] = d;
}
static Word __cdecl allocate(Word bytes) {
    event(0, bytes);
    return mode == 0 ? 0 : ptr(objects[0]);
}
static Word __fastcall construct(Word self, Word, Word owner) {
    event(1, normalized(self), owner);
    check(self == ptr(objects[0]));
    if (mode == 1) return 0;
    Word* object = objects[mode == 5 ? 1 : 0];
    object[0] = ptr(tables[mode >= 4 ? 1 : 0]);
    object[0x10 / 4] = owner;
    return ptr(object);
}
static Word initialize(Word kind, Word self, Word flag, Word first, Word second) {
    event(kind, normalized(self), flag, first, second);
    Word* object = reinterpret_cast<Word*>(self);
    object[0x14 / 4] = first;
    object[0x18 / 4] = second;
    if (mode == 4) object[0] = ptr(tables[0]);
    return mode == 3 ? 0 : 0xfedcba98;
}
static Word __stdcall initialize_a(Word self, Word flag, Word first, Word second) {
    return initialize(2, self, flag, first, second);
}
static Word __stdcall initialize_b(Word self, Word flag, Word first, Word second) {
    return initialize(3, self, flag, first, second);
}
static Word __fastcall log_enabled(Word self, Word) {
    event(4, normalized(self));
    return 0;
}
static void patch(Word rva, const void* target, BYTE saved[5], bool install) {
    BYTE* p = image + rva;
    DWORD old, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    if (install) {
        std::memcpy(saved, p, 5);
        p[0] = 0xe9;
        const Word rel = ptr(target) - ptr(p + 5);
        std::memcpy(p + 1, &rel, 4);
    } else std::memcpy(p, saved, 5);
    check(VirtualProtect(p, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
}
static void run(Word scenario, Word first, Word second, Word owner) {
    check(scenario < 6);
    mode = scenario; event_count = 0;
    std::memset(events, 0, sizeof(events));
    for (Word i = 0; i < 2; ++i)
        for (Word j = 0; j < object_words; ++j)
            objects[i][j] = 0xa5a50000 ^ (i << 12) ^ j;
    Word* logger = reinterpret_cast<Word*>(image + 0x67010);
    std::memset(logger, 0, 0x140);
    logger[0] = ptr(log_table);
    using Factory = Word (__stdcall*)(Word, Word, Word);
    const Word result = reinterpret_cast<Factory>(image + 0x2f40)(first, second, owner);
    const Word header[] = {normalized(result), event_count};
    check(std::fwrite(header, sizeof(Word), 2, stdout) == 2);
    check(std::fwrite(events, sizeof(Word), 20, stdout) == 20);
    for (Word i = 0; i < 2; ++i) {
        const Word table = objects[i][0];
        if (table == ptr(tables[0]) || table == ptr(tables[1])) objects[i][0] = normalized(table);
        check(std::fwrite(objects[i], sizeof(Word), object_words, stdout) == object_words);
    }
    logger[0] = normalized(logger[0]);
    check(std::fwrite(logger, sizeof(Word), logger_words, stdout) == logger_words);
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
    tables[0][0x64 / 4] = ptr(reinterpret_cast<const void*>(initialize_a));
    tables[1][0x64 / 4] = ptr(reinterpret_cast<const void*>(initialize_b));
    log_table[0x18 / 4] = ptr(reinterpret_cast<const void*>(log_enabled));
    BYTE saved_alloc[5], saved_ctor[5];
    patch(0x4c6da, reinterpret_cast<const void*>(allocate), saved_alloc, true);
    patch(0x3600, reinterpret_cast<const void*>(construct), saved_ctor, true);
    Word request[4];
    while (std::fread(request, sizeof(Word), 4, stdin) == 4)
        run(request[0], request[1], request[2], request[3]);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    patch(0x3600, reinterpret_cast<const void*>(construct), saved_ctor, false);
    patch(0x4c6da, reinterpret_cast<const void*>(allocate), saved_alloc, false);
    return FreeLibrary(module) ? 0 : 4;
}
