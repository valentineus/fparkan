// AniMesh.dll 0x0b620. Only allocation, release and the scene's QI are
// intercepted. The original resize, list copies and stores execute.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 18>;
static constexpr Word Base = 0x20000, ArenaWords = 640, MaxEvents = 12;
static constexpr Word Scenes = 192, Providers = 212, AltScenes = 232, AltProviders = 252;
static constexpr Word SceneObjects = 320, Table = 352, Allocations = 448;
static constexpr Word MethodMarker = 0xdec0de01;
using Reply = std::array<Word, 3 + MaxEvents * 4 + ArenaWords>;

static Word* arena;
static Word* query_output;
static Request input;
static Word events[MaxEvents][4], event_count, allocation_count;

static Word ptr(Word index) { return reinterpret_cast<Word>(arena + index); }
static void event(Word kind, Word a, Word b, Word c) {
    if (event_count >= MaxEvents) std::abort();
    Word* row = events[event_count++];
    row[0] = kind; row[1] = a; row[2] = b; row[3] = c;
}

static void* __cdecl allocate(Word bytes) {
    const Word ordinal = allocation_count++;
    event(1, bytes, ordinal, 0);
    if (query_output && input[15]) *query_output = input[15];
    if ((input[11] >> ordinal) & 1) return nullptr;
    if (input[12] == 1) return arena + Scenes + 1;
    if (input[12] == 2) return arena + Providers + 1;
    return arena + Allocations + 32 * ordinal;
}

static Word __cdecl release(void* address) {
    event(2, reinterpret_cast<Word>(address), 0, 0);
    if (input[13] == 1 && query_output) *query_output = input[15];
    if (input[13] == 2) {
        arena[0x2d4 / 4] = ptr(AltProviders);
        arena[0x2d8 / 4] = 1;
    }
    return 0xdeadbeef;
}

static Word __fastcall query(Word scene, Word id, Word* output) {
    query_output = output;
    event(3, scene, id, *output);
    if (input[9]) *output = input[10];
    if (input[14] == 1) {
        arena[0x2d8 / 4] = 2;
    } else if (input[14] == 2) {
        arena[0x2d4 / 4] = ptr(AltProviders);
        arena[0x2d8 / 4] = 1;
    } else if (input[14] == 3) {
        arena[0x2c8 / 4] = 1;
        arena[0x2d8 / 4] = 0;
    }
    return input[8];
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
    if (input[1] > 2 || input[2] > 5 || input[3] > 5 || input[4] > 8 ||
        input[5] > 8 || input[6] > 1 || input[7] > 1 || input[9] > 1 ||
        input[12] > 2 || input[13] > 2 || input[14] > 3 || input[16] > 2)
        std::abort();
    for (Word i = 0; i < ArenaWords; ++i) arena[i] = 0xabc00000u + i;
    arena[0x2c4 / 4] = ptr(input[6] ? AltScenes : Scenes);
    arena[0x2c8 / 4] = input[2]; arena[0x2cc / 4] = input[4];
    arena[0x2d4 / 4] = ptr(input[7] ? AltProviders : Providers);
    arena[0x2d8 / 4] = input[3]; arena[0x2dc / 4] = input[5];
    for (Word i = 0; i < 12; ++i) {
        const Word scene_index = (i + input[16]) % 3;
        arena[Scenes + i] = ptr(SceneObjects + 8 * scene_index);
        arena[AltScenes + i] = ptr(SceneObjects + 8 * ((scene_index + 1) % 3));
        arena[Providers + i] = 0x90000000u + i;
        arena[AltProviders + i] = 0x91000000u + i;
    }
    for (Word i = 0; i < 3; ++i) arena[SceneObjects + 8 * i] = ptr(Table);
    arena[Table] = reinterpret_cast<Word>(query);
    query_output = nullptr; event_count = allocation_count = 0;
    std::memset(events, 0, sizeof(events));
    void* entry = image + 0x0b620;
    Word* mesh = arena;
    const Word scene = ptr(SceneObjects + 8 * input[1]), flag = input[0], initial = input[17];
    Word result, final_output;
    // The original passes an uninitialized local at entry ESP-8 to QI.
    // Seed that exact word and read it immediately after the callee returns.
    __asm {
        push flag
        push scene
        mov eax, initial
        mov dword ptr [esp - 0x0c], eax
        mov ecx, mesh
        call entry
        mov result, eax
        mov eax, dword ptr [esp - 0x14]
        mov final_output, eax
    }
    Reply reply{};
    reply[0] = result; reply[1] = event_count; reply[2] = (flag & 0xff) ? final_output : initial;
    for (Word i = 0; i < MaxEvents; ++i)
        for (Word j = 0; j < 4; ++j) reply[3 + 4 * i + j] = events[i][j];
    for (Word i = 0; i < ArenaWords; ++i) reply[3 + MaxEvents * 4 + i] = arena[i];
    reply[3 + MaxEvents * 4 + Table] = MethodMarker;
    query_output = nullptr;
    return reply;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    arena = static_cast<Word*>(VirtualAlloc(reinterpret_cast<void*>(Base), 4096,
        MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (reinterpret_cast<Word>(arena) != Base) return 8;
    constexpr std::array<BYTE, 32> sha = {0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,
        0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,
        0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    const HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    constexpr Word alloc_sites[] = {0x0bf45, 0x0b69b, 0x0b7d4, 0x0b883};
    constexpr Word free_sites[] = {0x0bf71, 0x0b6ce, 0x0b80b, 0x0b8b6};
    BYTE alloc_saved[4][5], free_saved[4][5];
    for (Word i = 0; i < 4; ++i) {
        hook(image, alloc_sites[i], reinterpret_cast<Word>(allocate), 0x19466, alloc_saved[i]);
        hook(image, free_sites[i], reinterpret_cast<Word>(release), 0x1935d, free_saved[i]);
    }
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        const size_t n = std::fread(input.data(), 4, input.size(), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != input.size()) return 5;
        const Reply reply = run(image);
        if (std::fwrite(reply.data(), 4, reply.size(), stdout) != reply.size()) return 6;
    }
    for (Word i = 0; i < 4; ++i) {
        restore(image + free_sites[i], free_saved[i]);
        restore(image + alloc_sites[i], alloc_saved[i]);
    }
    return FreeLibrary(module) && VirtualFree(arena, 0, MEM_RELEASE) && !std::fflush(stdout) ? 0 : 7;
}
