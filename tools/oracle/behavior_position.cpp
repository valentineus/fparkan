// Behavior.dll +0x14f90. The provider query is controlled by this fixture.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static constexpr Word holder_id = 0x2000;
static Word owner[32], holder[24], receiver[1], table[9], source[16], output[5], log_table[7];
static Word mode, queries, logs;
static BYTE* image;

static void check(bool ok) { if (!ok) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static void __stdcall query(Word* self, Word selector, Word** out) {
    check(self == receiver && selector == 2 && *out == owner);
    ++queries;
    if (mode == 1 || mode == 11) *out = nullptr;
    else if (mode == 2) {} // Leave the original scratch word untouched.
    else if (mode == 6) *out = owner;
    else if (mode == 9 || mode == 10) *out = reinterpret_cast<Word*>(reinterpret_cast<BYTE*>(source) + 1);
    else *out = source;
    if (mode == 4) {
        source[3] = 0x80000000;
        source[7] = 0x7f800000;
        source[11] = 0xff800000;
    }
}

static Word __fastcall disabled_log(Word* self, Word) {
    check(self == reinterpret_cast<Word*>(image + 0x67010));
    ++logs;
    return 0;
}

struct Image { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(Image) == 108);
alignas(16) static BYTE saved[512];

static void words(const char* label, const Word* p, Word count, bool owner_words) {
    std::printf("%s", label);
    for (Word i = 0; i < count; ++i) {
        Word value = p[i];
        if (owner_words && i == 8 && mode != 6 && value == ptr(holder)) value = holder_id;
        std::printf(" %08x", value);
    }
    std::puts("");
}

static void run(Word test_mode, const Word* request = nullptr, Word* response = nullptr) {
    mode = test_mode;
    queries = logs = 0;
    std::memset(owner, 0, sizeof(owner));
    std::memset(holder, 0, sizeof(holder));
    std::memset(source, 0, sizeof(source));
    std::memset(log_table, 0, sizeof(log_table));
    for (Word i = 0; i < 5; ++i) output[i] = 0x12340000 + i;
    owner[3] = 0x3f800000; owner[7] = 0x40000000; owner[11] = 0x40400000;
    source[3] = 0x3f000000; source[7] = 0xbf800000; source[11] = 0x40600000;
    if (mode == 5) {
        source[3] = 0x7f800001; source[7] = 0x80000000; source[11] = 1;
    }
    if (mode == 8) {
        source[3] = 0x7fc12345; source[7] = 0x7f800000; source[11] = 0xff800000;
    }
    if (mode == 9 || mode == 10) {
        std::memset(source, 0xa5, sizeof(source));
        const Word values[] = {0x3f000000, 0xbf800000, 0x40600000};
        for (Word i = 0; i < 3; ++i)
            std::memcpy(reinterpret_cast<BYTE*>(source) + 1 + 0xc + i * 0x10, &values[i], 4);
    }
    if (request) {
        owner[3] = request[1]; owner[7] = request[2]; owner[11] = request[3];
        for (Word i = 0; i < 3; ++i)
            std::memcpy(reinterpret_cast<BYTE*>(source) + (mode == 9 || mode == 10 ? 1 : 0) + 0xc + i * 0x10,
                        request + 4 + i, 4);
    }
    owner[8] = ptr(holder);
    holder[0x5c / 4] = ptr(receiver);
    receiver[0] = ptr(table);
    table[8] = ptr(reinterpret_cast<void*>(query));
    auto* logger = reinterpret_cast<Word*>(image + 0x67010);
    std::memset(logger, 0, 0x140);
    logger[0] = ptr(log_table);
    log_table[6] = ptr(reinterpret_cast<void*>(disabled_log));
    Word* destination = mode == 3 ? source + 7 : mode == 6 ? owner + 7 :
                        mode == 7 ? source + 9 : mode == 10 ? reinterpret_cast<Word*>(reinterpret_cast<BYTE*>(source) + 0x1d) :
                        mode == 9 || mode == 11 ? reinterpret_cast<Word*>(reinterpret_cast<BYTE*>(output) + 5) : output + 1;

    Image initial{}, before{}, after{};
    initial.control = 0x007f;
    initial.tags = 0xffff;
    const Word one = 0x3f800000, zero = 0;
    __asm {
        fxsave saved
        frstor initial
        fld dword ptr [one]
        fld dword ptr [zero]
        fnsave before
        frstor before
    }
    using Entry = Word* (__thiscall*)(void*, Word*);
    Word* result = reinterpret_cast<Entry>(image + 0x14f90)(owner, destination);
    __asm {
        fnsave after
        fxrstor saved
    }
    check(after.control % 0x10000 == 0x007f);
    if (response) {
        response[0] = result == destination;
        response[1] = queries;
        response[2] = logs;
        std::memcpy(response + 3, owner, sizeof(owner));
        if (mode != 6 && response[3 + 8] == ptr(holder)) response[3 + 8] = holder_id;
        std::memcpy(response + 35, source, sizeof(source));
        std::memcpy(response + 51, output, sizeof(output));
        response[56] = after.status & 0xffff;
        response[57] = after.tags & 0xffff;
        std::memcpy(response + 58, after.st, sizeof(after.st));
        return;
    }
    std::printf("C %u %u %u %u\n", mode, result == destination, queries, logs);
    words("O", owner, 32, true);
    words("S", source, 16, false);
    words("D", output, 5, false);
    std::printf("F %04x %04x", after.status & 0xffff, after.tags & 0xffff);
    for (const auto& reg : after.st) for (BYTE byte : reg) std::printf("%02x", byte);
    std::puts("");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--batch") != 0)) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99};
    HMODULE module = map_gog_image(argv[1], 446464, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    if (argc == 3) {
        if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
        Word request[7], response[78];
        while (std::fread(request, sizeof(request), 1, stdin) == 1) {
            if (request[0] >= 12) return 5;
            run(request[0], request, response);
            if (std::fwrite(response, sizeof(response), 1, stdout) != 1) return 6;
        }
        if (std::ferror(stdin) || std::fflush(stdout) != 0) return 7;
    } else for (Word i = 0; i < 12; ++i) run(i);
    FreeLibrary(module);
    return 0;
}
