// Controlled AniMesh.dll 0x0bf20 pointer-array resize. Only the allocator
// and release calls are intercepted. The original copy and stores execute.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 7>;
using Reply = std::array<Word, 5 + 32>;
static_assert(sizeof(void*) == 4);
static constexpr Word Base = 0x20000;
static constexpr Word Sources[] = {8, 9, 0, 1, 0};
static constexpr Word Destinations[] = {0, 16, 9, 7, 0, 1};
static constexpr Word ArenaWords = 32;
static Word* arena;
static Request input;
static Word allocations, allocation_bytes, releases, released;

static Word ptr(Word index) { return reinterpret_cast<Word>(arena + index); }

static void* __cdecl allocate(Word bytes) {
    ++allocations;
    allocation_bytes = bytes;
    if (input[5] == 1) {
        arena[1] = ptr(8); arena[2] = 2; arena[3] = 0x22222222;
    } else if (input[5] == 2) {
        arena[1] = 0; arena[2] = 0;
    }
    return input[4] == 0 ? nullptr : arena + Destinations[input[4]];
}

static Word __cdecl release(void* address) {
    ++releases;
    released = reinterpret_cast<Word>(address);
    if (input[6]) {
        arena[1] = ptr(12); arena[2] = 0x55555555; arena[3] = 0x66666666;
    }
    // The caller must reload the new allocation after this call.
    return 0xdeadbeef;
}

static void hook(BYTE* image, Word site, Word target, Word original, BYTE* saved) {
    BYTE* at = image + site;
    if (*at != 0xe8) std::abort();
    Word displacement;
    std::memcpy(&displacement, at + 1, 4);
    if (reinterpret_cast<Word>(at + 5) + displacement != reinterpret_cast<Word>(image + original))
        std::abort();
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) std::abort();
    std::memcpy(saved, at, 5);
    displacement = target - reinterpret_cast<Word>(at + 5);
    std::memcpy(at + 1, &displacement, 4);
    if (!FlushInstructionCache(GetCurrentProcess(), at, 5) ||
        !VirtualProtect(at, 5, protection, &ignored)) std::abort();
}

static void restore(BYTE* at, const BYTE* saved) {
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) std::abort();
    std::memcpy(at, saved, 5);
    if (!FlushInstructionCache(GetCurrentProcess(), at, 5) ||
        !VirtualProtect(at, 5, protection, &ignored)) std::abort();
}

static Reply run(BYTE* image) {
    if (input[3] >= std::size(Sources) || input[4] >= std::size(Destinations) ||
        input[5] > 2 || input[6] > 1 || input[2] > 5 ||
        (input[3] == 4 && input[2] != 0)) std::abort();
    for (Word i = 0; i < ArenaWords; ++i) arena[i] = 0xabc00000u + i;
    arena[1] = input[3] == 4 ? 0 : ptr(Sources[input[3]]);
    arena[2] = input[2]; arena[3] = input[1];
    allocations = allocation_bytes = releases = released = 0;
    void* entry = image + 0x0bf20;
    Word* descriptor = arena;
    const Word requested = input[0];
    Word return_value = 0;
    __asm {
        push requested
        mov ecx, descriptor
        call entry
        mov return_value, eax
    }
    Reply result{};
    result[0] = return_value; result[1] = allocations; result[2] = allocation_bytes;
    result[3] = releases; result[4] = released;
    for (Word i = 0; i < ArenaWords; ++i) result[5 + i] = arena[i];
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    // Use the same virtual address as the Rust fixture. All returned words,
    // including raw integers that resemble pointers, then compare unchanged.
    arena = static_cast<Word*>(VirtualAlloc(reinterpret_cast<void*>(Base), 4096,
        MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (reinterpret_cast<Word>(arena) != Base) return 8;
    constexpr std::array<BYTE, 32> sha = {0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,
        0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,
        0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    const HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    BYTE alloc_call[5], free_call[5];
    hook(image, 0x0bf45, reinterpret_cast<Word>(allocate), 0x19466, alloc_call);
    hook(image, 0x0bf71, reinterpret_cast<Word>(release), 0x1935d, free_call);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        const size_t n = std::fread(input.data(), 4, input.size(), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != input.size()) return 5;
        const Reply reply = run(image);
        if (std::fwrite(reply.data(), 4, reply.size(), stdout) != reply.size()) return 6;
    }
    restore(image + 0x0bf71, free_call);
    restore(image + 0x0bf45, alloc_call);
    return FreeLibrary(module) && VirtualFree(arena, 0, MEM_RELEASE) && !std::fflush(stdout) ? 0 : 7;
}
