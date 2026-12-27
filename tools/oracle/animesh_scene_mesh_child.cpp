// Run the original scene notification, mesh adjustors and child-list owner.
// Only the scene QI and the allocator/release calls are controlled.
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
static_assert(sizeof(void*) == 4);
static constexpr Word Base = 0x24000000, ArenaWords = 1024, Steps = 4, MaxEvents = 24;
static constexpr Word Scenes = 0x400, Providers = 0x440, Scene = 0x600, Table = 0x800;
static constexpr Word Allocations = 0xa00, MethodMarker = 0xdec0de01;
static constexpr Word sequences[][Steps] = {{2, 3, 0, 0}, {2, 2, 3, 3}, {3, 2, 3, 3}, {2, 3, 2, 3}};
using Reply = std::array<Word, 2 + Steps * 8 + MaxEvents * 4 + ArenaWords>;
static Word* arena;
static Request input;
static Word events[MaxEvents][4], event_count, allocation_count;

static Word ptr(Word offset) { return reinterpret_cast<Word>(arena) + offset; }
static Word& field(Word offset) { return arena[offset / 4]; }
static void event(Word kind, Word a, Word b, Word c) {
    if (event_count >= MaxEvents) std::abort();
    Word* row = events[event_count++];
    row[0] = kind; row[1] = a; row[2] = b; row[3] = c;
}

static void* __cdecl allocate(Word bytes) {
    const Word ordinal = allocation_count++;
    event(1, bytes, ordinal, 0);
    return (input[3] >> ordinal) & 1 ? nullptr : reinterpret_cast<void*>(ptr(Allocations + ordinal * 0x40));
}
static Word __cdecl release(void* address) {
    event(2, reinterpret_cast<Word>(address), 0, 0);
    return 0xdeadbeef;
}
static Word __fastcall query(Word scene, Word id, Word* output) {
    event(3, scene, id, input[6]);
    *output = input[6];
    return input[2];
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
    if (input[0] > 1 || input[1] > 1 || input[3] > 7 || input[4] > 3 || input[5] > 2)
        std::abort();
    for (Word i = 0; i < ArenaWords; ++i) arena[i] = 0xabc00000u + i;
    field(0) = reinterpret_cast<Word>(image + 0x2057c);
    field(4) = reinterpret_cast<Word>(image + 0x2053c);
    field(8) = reinterpret_cast<Word>(image + 0x2050c);
    field(0x2c4) = ptr(Scenes); field(0x2c8) = 0; field(0x2cc) = 4 * input[5];
    field(0x2d4) = ptr(Providers); field(0x2d8) = 0; field(0x2dc) = 4 * input[5];
    field(Scene) = ptr(Table);
    field(Scene + 0x140) = ptr(4 + 4 * input[0]);
    field(Scene + 0x158) = 0; field(Scene + 0x170) = 0;
    field(Table) = reinterpret_cast<Word>(&query);
    event_count = allocation_count = 0;
    std::memset(events, 0, sizeof(events));
    using Notify = void (__stdcall*)(Word*, Word*, Word);
    using Direct = Word (__fastcall*)(Word*, Word, Word*);
    auto notify = reinterpret_cast<Notify>(image + 0x1ba0);
    auto direct = reinterpret_cast<Direct>(image + (input[0] ? 0x75e0 : 0x75b0));
    Reply reply{};
    Word n = input[4] == 0 ? 2 : 4;
    reply[0] = n;
    for (Word i = 0; i < n; ++i) {
        const Word kind = sequences[input[4]][i];
        Word packet[2] = {kind, ptr(Scene)};
        Word eax = 0xffffffff;
        if (input[1]) {
            eax = direct(arena + 1 + input[0], 0x15, packet);
        } else {
            notify(arena + Scene / 4, arena + Scene / 4, kind);
        }
        Word* header = reply.data() + 2 + 8 * i;
        header[0] = eax; header[1] = field(0x2c8); header[2] = field(0x2d8);
        header[3] = field(0x2c4); header[4] = field(0x2d4);
        header[5] = field(0x2cc); header[6] = field(0x2dc); header[7] = event_count;
    }
    reply[1] = event_count;
    for (Word i = 0; i < MaxEvents; ++i)
        for (Word j = 0; j < 4; ++j) reply[2 + Steps * 8 + 4 * i + j] = events[i][j];
    const Word start = 2 + Steps * 8 + MaxEvents * 4;
    for (Word i = 0; i < ArenaWords; ++i) reply[start + i] = arena[i];
    // Only the code pointers differ from the Rust fixture's RVA markers.
    reply[start] = 0x2057c; reply[start + 1] = 0x2053c; reply[start + 2] = 0x2050c;
    reply[start + Table / 4] = MethodMarker;
    return reply;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    arena = static_cast<Word*>(VirtualAlloc(reinterpret_cast<void*>(Base), 4096,
        MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (reinterpret_cast<Word>(arena) != Base) {
        const DWORD error = GetLastError();
        MEMORY_BASIC_INFORMATION region{};
        const SIZE_T queried = VirtualQuery(reinterpret_cast<void*>(Base), &region, sizeof(region));
        std::fprintf(stderr, "VirtualAlloc(%p) failed, error=%lu, VirtualQuery=%zu, "
            "region=%p, allocation=%p, size=%zu, state=%lu, protect=%lu\n",
            reinterpret_cast<void*>(Base), error, queried, region.BaseAddress, region.AllocationBase,
            region.RegionSize, region.State, region.Protect);
        return 8;
    }
    constexpr std::array<BYTE, 32> sha = {0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,
        0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,
        0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    const HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    if (*reinterpret_cast<Word*>(image + 0x2053c + 8) != reinterpret_cast<Word>(image + 0x75b0) ||
        *reinterpret_cast<Word*>(image + 0x2050c + 8) != reinterpret_cast<Word>(image + 0x75e0) ||
        *reinterpret_cast<Word*>(image + 0x201d4 + 0x50) != reinterpret_cast<Word>(image + 0x1ba0))
        return 9;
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
