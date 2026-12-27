// GOG ArealMap.dll 0x2e1ce and 0x2e7ef, x86 CRT delete boundary.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>

using Word = std::uint32_t;
using Allocate = void* (__cdecl*)(size_t);
static Word calls, seen_heap, seen_flags, seen_block, actual_result, injected_result;
static bool inject;

static __declspec(noinline) BOOL WINAPI observe_free(HANDLE heap, DWORD flags, void* block) {
    ++calls;
    seen_heap = reinterpret_cast<Word>(heap);
    seen_flags = flags;
    seen_block = reinterpret_cast<Word>(block);
    actual_result = static_cast<Word>(HeapFree(heap, flags, block));
    return static_cast<BOOL>(inject ? injected_result : actual_result);
}

static Word invoke(Word entry, void* block, Word incoming_eax) {
    Word result;
    __asm {
        mov eax, incoming_eax
        push block
        call entry
        mov result, eax
        add esp, 4
    }
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    const Word image = reinterpret_cast<Word>(module);
    const Word mode = *reinterpret_cast<Word*>(image + 0x44b64);
    const Word heap = *reinterpret_cast<Word*>(image + 0x44b60);
    if (mode != 1 || !heap) return 5;

    auto* iat = reinterpret_cast<Word*>(image + 0x39050);
    const Word original = *iat;
    DWORD protection, ignored;
    if (!VirtualProtect(iat, sizeof(Word), PAGE_READWRITE, &protection)) return 6;
    *iat = reinterpret_cast<Word>(observe_free);
    if (!VirtualProtect(iat, sizeof(Word), protection, &ignored)) return 7;
    const auto allocate = reinterpret_cast<Allocate>(image + 0x2e244);

    for (Word entry : {0x2e7efu, 0x2e1ceu}) {
        calls = 0;
        if (invoke(image + entry, nullptr, 0xa5a5a5a5) != 0xa5a5a5a5 || calls != 0) return 8;
        for (Word test = 0; test < 3; ++test) {
            void* block = allocate(0x80);
            if (!block) return 9;
            calls = 0;
            inject = test != 0;
            injected_result = test == 1 ? 0 : 0x12345678;
            const Word eax = invoke(image + entry, block, 0xa5a5a5a5);
            const Word expected = inject ? injected_result : actual_result;
            if (calls != 1 || seen_heap != heap || seen_flags != 0 ||
                seen_block != reinterpret_cast<Word>(block) || actual_result != 1 || eax != expected) return 10;
            std::printf("mode=1 entry=%x case=%u eax=%08x calls=%u\n", entry, test, eax, calls);
        }
    }
    if (!VirtualProtect(iat, sizeof(Word), PAGE_READWRITE, &protection)) return 11;
    *iat = original;
    if (!VirtualProtect(iat, sizeof(Word), protection, &ignored)) return 12;
    return FreeLibrary(module) ? 0 : 13;
}
