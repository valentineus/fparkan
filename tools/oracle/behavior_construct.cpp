// Behavior.dll +da70/+da90/+df60 and the +3600 prefix ending at +36f6.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static constexpr Word object_words = 0xc3c / 4;
static BYTE* image;
alignas(16) static BYTE host_fp[512];
static const WORD control = 0x007f;
struct FpImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpImage) == 108);
static FpImage captured;
alignas(16) static Word object[object_words];
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool value) { if (!value) std::abort(); }

// Return from the original constructor at the boundary, restoring its SEH
// registration and saved registers. The later constructor is never executed.
#pragma warning(push)
#pragma warning(disable: 4733)
__declspec(naked) static void stop_prefix() {
    __asm {
        fnsave captured
        mov ecx, [esp + 20h]
        mov dword ptr fs:[0], ecx
        mov eax, esi
        pop edi
        pop esi
        pop ebp
        pop ebx
        add esp, 1ch
        ret 4
    }
}
#pragma warning(pop)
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
static void run(const Word* q) {
    const Word op = q[0], source = q[1], dest = q[2];
    check(op < 4 && source <= 0x80 && dest <= 0x80);
    for (Word i = 0; i < object_words; ++i) object[i] = q[13] ^ (i * 0x9e3779b9u);
    std::memcpy(image + 0x66b88, q + 8, 20);
    std::memcpy(image + 0x5d0e0, q + 6, 8);
    BYTE* base = reinterpret_cast<BYTE*>(object);
    Word result = 0;
    __asm {
        fxsave host_fp
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw word ptr [control]
        fld1
        fldz
    }
    if (op < 2) {
        using Copy = Word (__thiscall*)(void*, const void*);
        result = reinterpret_cast<Copy>(image + (op == 0 ? 0xda70 : 0xda90))(base + dest, base + source);
    } else if (op == 2) {
        using Timer = Word (__thiscall*)(void*, Word, Word);
        result = reinterpret_cast<Timer>(image + 0xdf60)(base + dest, q[4], q[5]);
    } else {
        using Prefix = Word (__thiscall*)(void*, Word);
        result = reinterpret_cast<Prefix>(image + 0x3600)(base, q[3]);
    }
    if (op != 3) {
        __asm { fnsave captured }
    }
    __asm { fxrstor host_fp }
    check(result == ptr(base + (op == 3 ? 0 : dest)));
    const Word normalized_result = result - ptr(base);
    check(std::fwrite(&normalized_result, 4, 1, stdout) == 1);
    check(std::fwrite(image + 0x5d0e0, 1, 8, stdout) == 8);
    check(std::fwrite(image + 0x66b88, 1, 20, stdout) == 20);
    auto output = std::array<Word, object_words>{};
    std::memcpy(output.data(), object, sizeof(object));
    if (op == 3) {
        for (const Word offset : {0u, 4u, 8u, 0xcu, 0x7cu}) {
            check(output[offset / 4] >= ptr(image) && output[offset / 4] - ptr(image) < 0x70000);
            output[offset / 4] = 0x10000000 + output[offset / 4] - ptr(image);
        }
    }
    check(std::fwrite(output.data(), 4, output.size(), stdout) == output.size());
    const Word fp[] = {captured.status & 0xffff, captured.tags & 0xffff};
    check((captured.control & 0xffff) == control);
    check(std::fwrite(fp, 4, 2, stdout) == 2);
    check(std::fwrite(captured.st, 1, sizeof(captured.st), stdout) == sizeof(captured.st));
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
    BYTE saved[5];
    patch(0x36f6, reinterpret_cast<const void*>(stop_prefix), saved, true);
    Word request[14];
    while (std::fread(request, 4, 14, stdin) == 14) run(request);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    patch(0x36f6, reinterpret_cast<const void*>(stop_prefix), saved, false);
    return FreeLibrary(module) ? 0 : 4;
}
