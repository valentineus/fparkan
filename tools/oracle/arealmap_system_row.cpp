// ArealMap.dll +20310. No calculated row pointer is dereferenced.
// Build x86 with /std:c++17 /O2 /W4 /WX /MT /arch:IA32.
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
static constexpr Word Base = 0x10000000, Stream = 0x55667788;
static const BYTE* image;
static BYTE* system_object;
static std::array<Word, 8> input;
static std::array<Word, 59> reply;
static Word event_count;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word read(Word offset) {
    Word value;
    std::memcpy(&value, system_object + offset, 4);
    return value;
}
static void write(Word offset, Word value) { std::memcpy(system_object + offset, &value, 4); }
static void set_flags(Word flags) {
    Word env[7];
    __asm { fnstenv env }
    env[1] = (env[1] & ~0x3fu) | flags;
    __asm { fldenv env }
}
template<Word Rva> __declspec(noinline) static Word __fastcall log_call(Word receiver, Word, Word arg) {
    check(event_count < 2);
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    Word* event = reply.data() + 44 + event_count++ * 7;
    event[0] = Rva; event[1] = site;
    event[2] = receiver == ptr(image) + 0x43420 ? Base + 0x43420 : receiver;
    event[3] = arg == ptr(image) + 0x3e6c0 ? Base + 0x3e6c0 : arg;
    event[4] = read(0x28); event[5] = read(0x3c); event[6] = read(0x30);
    if constexpr (Rva == 0x2d360) {
        if (input[4] & 1) write(0x28, read(0x28) ^ 0xa5a5a5a5);
    } else {
        if (input[4] & 2) {
            write(0x3c, 0);
            write(0x30, read(0x30) ^ 0x89abcdef);
        }
    }
    set_flags(input[5] & 63);
    return Rva == 0x2d360 ? Stream : 0x98765432;
}
struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch hook(Word rva, const void* dest) {
    BYTE* at = const_cast<BYTE*>(image) + rva;
    Patch saved{at, {}};
    std::memcpy(saved.old.data(), at, 5);
    DWORD old, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    at[0] = 0xe9;
    const Word relative = ptr(dest) - ptr(at + 5);
    std::memcpy(at + 1, &relative, 4);
    check(VirtualProtect(at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    return saved;
}
static void unhook(const Patch& saved) {
    DWORD old, ignored;
    check(VirtualProtect(saved.at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(saved.at, saved.old.data(), 5);
    check(VirtualProtect(saved.at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), saved.at, 5) != 0);
}
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);
static void run_case() {
    reply.fill(0); event_count = 0;
    std::array<BYTE, 80> storage;
    storage.fill(0xcc);
    system_object = storage.data() + 4 + (input[6] & 1);
    write(0x28, input[0]); write(0x3c, input[1]); write(0x30, input[2]);
    const Word cw = 0x007f, seed = 0x3fc00000, index = input[3];
    const Word object = ptr(system_object);
    BYTE* entry = const_cast<BYTE*>(image) + 0x20310;
    FpuImage before{}, after{};
    __asm { fninit }
    __asm { fldcw cw }
    __asm { fld dword ptr [seed] }
    __asm { fnsave before }
    std::memset(before.st[1], 0, 70);
    before.status |= input[7] & 63;
    Word result;
    __asm {
        frstor before
        push index
        push object
        call entry
        mov result, eax
        fnsave after
    }
    reply[0] = after.status & 0xffff;
    reply[1] = after.tags & 0xffff;
    std::memcpy(reply.data() + 2, after.st, 80);
    std::memcpy(reply.data() + 22, storage.data(), storage.size());
    reply[42] = result; reply[43] = event_count;
    reply[58] = after.control & 0xffff;
    check(std::fwrite(reply.data(), sizeof(Word), reply.size(), stdout) == reply.size());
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
    image = reinterpret_cast<const BYTE*>(module);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    const Patch open = hook(0x2d360, reinterpret_cast<const void*>(log_call<0x2d360>));
    const Patch text = hook(0x2ced0, reinterpret_cast<const void*>(log_call<0x2ced0>));
    while (true) {
        const size_t n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(input));
        run_case();
    }
    unhook(text); unhook(open);
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
