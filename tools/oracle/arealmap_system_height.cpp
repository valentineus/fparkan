// ArealMap.dll +21490. Compare the x87 image, stream calls and virtual query.
// Build with the x86 MSVC tools, /std:c++17 /O2 /W4 /WX /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static BYTE* image;
static Word initial_flags, log_flags, query_flags, result, output;
static std::array<std::array<Word, 4>, 40> events;
static std::array<Word, 16> observed;
static Word event_count;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static void word(Word value) { check(std::fwrite(&value, 4, 1, stdout) == 1); }
static Word normalize(Word value) {
    return value >= ptr(image) && value < ptr(image) + 0x4a000
        ? 0x10000000 + value - ptr(image) : value;
}
// Set only the six masked exception flags, retaining the rest of the x87 state.
static void set_flags(Word flags) {
    Word env[7];
    __asm { fnstenv env }
    env[1] = (env[1] & ~0x3fu) | flags;
    __asm { fldenv env }
}
static void event(Word rva, Word site, Word receiver, Word arg) {
    check(event_count < events.size());
    events[event_count++] = {rva, site, receiver, arg};
}
template<Word Rva> __declspec(noinline) static Word __fastcall log_call(Word receiver, Word, Word arg) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    event(Rva, site, normalize(receiver), normalize(arg));
    set_flags(log_flags);
    return receiver;
}
static Word __fastcall terrain_query(Word* self, Word mode, Word* point, Word* options, Word* out) {
    check(mode == 2 && options == point + 3 && out == point + 11 && self[0] != 0);
    event(0x216ac, 0x216ac, 0x5000, mode);
    std::memcpy(observed.data(), point, sizeof(observed));
    out[7] = output;
    set_flags(query_flags);
    return result;
}
struct Patch { BYTE* at; std::array<BYTE, 5> bytes; };
static Patch hook(Word rva, const void* destination) {
    BYTE* p = image + rva;
    Patch saved{p, {}};
    std::memcpy(saved.bytes.data(), p, 5);
    DWORD old, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    p[0] = 0xe9;
    const Word relative = ptr(destination) - ptr(p + 5);
    std::memcpy(p + 1, &relative, 4);
    check(VirtualProtect(p, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
    return saved;
}
static void unhook(const Patch& saved) {
    DWORD old, ignored;
    check(VirtualProtect(saved.at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(saved.at, saved.bytes.data(), 5);
    check(VirtualProtect(saved.at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), saved.at, 5) != 0);
}
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);
static void run_case(Word x, Word y) {
    std::array<Word, 7> system{};
    std::array<Word, 1> terrain{};
    std::array<Word, 9> table{};
    table[8] = ptr(reinterpret_cast<const void*>(terrain_query));
    terrain[0] = ptr(table.data());
    system[6] = ptr(terrain.data());
    const Word seed = 0x3fc00000, cw = 0x007f;
    FpuImage before{}, after{};
    BYTE* entry = image + 0x21490;
    Word* object = system.data();
    event_count = 0;
    __asm { fninit }
    __asm { fldcw cw }
    __asm { fld dword ptr [seed] }
    __asm { fnsave before }
    std::memset(before.st[1], 0, 70);
    before.status |= initial_flags;
    __asm {
        frstor before
        push y
        push x
        mov ecx, object
        call entry
        fnsave after
    }
    word(after.status & 0xffff);
    word(after.tags & 0xffff);
    check(std::fwrite(after.st, 1, sizeof(after.st), stdout) == sizeof(after.st));
    for (Word v : observed) word(v);
    word(event_count);
    for (Word i = 0; i < event_count; ++i) for (Word v : events[i]) word(v);
}
static void run() {
    const Patch open = hook(0x2d360, reinterpret_cast<const void*>(log_call<0x2d360>));
    const Patch text = hook(0x2ced0, reinterpret_cast<const void*>(log_call<0x2ced0>));
    const Patch number = hook(0x2cfe0, reinterpret_cast<const void*>(log_call<0x2cfe0>));
    const Word values[] = {0x3f800000, 0x80000000, 0x7fc00000, 0x7f800001, 1, 0xff800000};
    for (initial_flags = 0; initial_flags < 64; ++initial_flags) {
        for (log_flags = 0; log_flags < 64; ++log_flags) {
            query_flags = (initial_flags + 3 * log_flags) & 63;
            for (result = 0; result < 2; ++result) {
                output = values[(initial_flags + log_flags) % 6];
                run_case(0x80000000 | initial_flags, 0x3f800000 | log_flags);
            }
        }
    }
    unhook(number); unhook(text); unhook(open);
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<BYTE*>(module);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    run();
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
