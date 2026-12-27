// ArealMap MException copy and format dispatch. Build as x86.
#include "gog_image.h"
#include <array>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static BYTE* image;
static BYTE* object;
static char* summary;
static char* detail;
static std::array<std::array<Word, 5>, 2> calls;
static unsigned count;

static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool value) { if (!value) std::abort(); }
static void* __cdecl trace_format(char* dest, const char* fmt, ...) {
    check(count < calls.size());
    auto& call = calls[count++];
    call = {dest == summary ? 1u : dest == detail ? 2u : 0u,
            address(fmt) - address(image), 0, 0, 0};
    check(call[0] != 0);
    if (call[1] == 0x3fe08 || call[1] == 0x3fe24) {
        va_list args;
        va_start(args, fmt);
        if (call[1] == 0x3fe08) {
            call[2] = 1;
            call[3] = va_arg(args, Word);
        } else {
            call[2] = 2;
            call[3] = va_arg(args, Word) - address(image);
            call[4] = va_arg(args, Word) - address(object);
        }
        va_end(args);
    } else {
        check(call[1] == 0x3fdf0);
    }
    return nullptr;
}

struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch patch(Word site) {
    BYTE* at = image + site;
    Patch p{at, {}};
    std::memcpy(p.old.data(), at, 5);
    Word rel;
    std::memcpy(&rel, at + 1, 4);
    check(at[0] == 0xe8 && address(at + 5) + rel == address(image + 0x2e460));
    rel = address(reinterpret_cast<void*>(&trace_format)) - address(at + 5);
    DWORD old, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &old));
    std::memcpy(at + 1, &rel, 4);
    FlushInstructionCache(GetCurrentProcess(), at, 5);
    check(VirtualProtect(at, 5, old, &ignored));
    return p;
}
static void restore(const Patch& p) {
    DWORD old, ignored;
    check(VirtualProtect(p.at, 5, PAGE_EXECUTE_READWRITE, &old));
    std::memcpy(p.at, p.old.data(), 5);
    FlushInstructionCache(GetCurrentProcess(), p.at, 5);
    check(VirtualProtect(p.at, 5, old, &ignored));
}
static void write_word(Word word) { check(std::fwrite(&word, 4, 1, stdout) == 1); }

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,
        0x19,0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    HMODULE module = map_gog_image(argv[1], 294912, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    using Copy = void* (__fastcall*)(void*, void*, const void*);
    using Format = void (__fastcall*)(void*, void*, char*, char*);
    auto copy = reinterpret_cast<Copy>(image + 0x2c9a0);
    auto format = reinterpret_cast<Format>(image + 0x2ca10);
    const std::array<Patch, 3> patches = {patch(0x2ca21), patch(0x2ca4c), patch(0x2ca62)};
    constexpr std::array<Word, 17> codes = {
        0,1,2,3,4,5,6,7,8,9,10,11,12,13,0xffffffff,0x80000000,0x7fffffff};
    constexpr std::array<Word, 4> lengths = {0,1,254,255};
    for (Word code : codes) for (Word length : lengths) {
        std::array<BYTE, 0x108> src, dst;
        src.fill(0xcc);
        dst.fill(0xcd);
        std::memcpy(src.data() + 4, &code, 4);
        for (Word i = 0; i < length; ++i) src[8 + i] = static_cast<BYTE>('A' + i % 26);
        if (length < 255) src[8 + length] = 0;
        object = dst.data();
        check(copy(object, nullptr, src.data()) == object);
        Word native_table;
        std::memcpy(&native_table, dst.data(), 4);
        check(native_table == address(image + 0x39be0));
        Word table = 0x39be0;
        std::memcpy(dst.data(), &table, 4);
        write_word(code);
        write_word(length);
        check(std::fwrite(dst.data(), dst.size(), 1, stdout) == 1);
        // A 255-byte message has no terminator in the copied object.
        if (length == 255) { write_word(0); continue; }
        char s[512]{}, d[512]{};
        summary = s;
        detail = d;
        count = 0;
        format(object, nullptr, summary, detail);
        write_word(count);
        for (unsigned i = 0; i < count; ++i)
            check(std::fwrite(calls[i].data(), sizeof(Word), calls[i].size(), stdout) == calls[i].size());
    }
    for (auto it = patches.rbegin(); it != patches.rend(); ++it) restore(*it);
    return FreeLibrary(module) ? 0 : 4;
}
