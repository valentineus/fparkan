// ArealMap.dll RVA 0x20d80. Standalone x86 oracle for the release sequence.
// Build from a Visual Studio x86 tools prompt
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\arealmap_system_release.cpp /Fo:target\tmp\arealmap-system-release.obj /Fe:target\tmp\arealmap-system-release.exe
// target\tmp\arealmap-system-release.exe "C:\GOG Games\Parkan - Iron Strategy\ArealMap.dll"
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Release = Word (__fastcall*)(Word*);
using Alloc = void* (__cdecl*)(Word);
using Clear = void (__fastcall*)(Word*, Word);
static_assert(sizeof(void*) == 4);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool b, int line) {
    if (!b) { std::fprintf(stderr, "check at %d\n", line); std::abort(); }
}
#define CHECK(x) check((x), __LINE__)
static Word* owner;
static Clear clear_array, clear_grid;
static std::array<Word, 8> events;
static unsigned event_count;
static void event(Word id) { CHECK(event_count < events.size()); events[event_count++] = id; }
static Word __fastcall first(Word* p, Word) {
    CHECK(p == owner + 0x24 / 4 && p[1] == 3);
    event(1); clear_array(p, 0); return 0;
}
static Word __fastcall second(Word* p, Word) {
    CHECK(p == owner + 0x38 / 4 && owner[0x28 / 4] == 0);
    event(2); clear_array(p, 0); return 0;
}
static Word __fastcall grid(Word* p, Word) {
    CHECK(p == owner + 0x1b8 / 4 && owner[0x3c / 4] == 0);
    event(3); clear_grid(p, 0); return 0;
}
static Word __fastcall library(Word*, Word) {
    CHECK(owner[0x1c / 4] != 0 && owner[0x1c4 / 4] == 0); event(4); return 0;
}
static Word __fastcall config(Word*, Word) {
    CHECK(owner[0x1c / 4] == 0 && owner[0x20 / 4] == 0 && owner[0x234 / 4] != 0);
    event(5); return 0;
}
static Word __fastcall deleting(Word* p, Word, Word flags) {
    CHECK(p == owner && flags == 1);
    CHECK(owner[0x1c / 4] == 0 && owner[0x20 / 4] == 0 && owner[0x234 / 4] == 0);
    CHECK(owner[0x1c8 / 4] == 0x11223344); event(6); return 0xabcdef01;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    CHECK(file);
    const HMODULE image = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    CHECK(image);
    auto call = reinterpret_cast<Release>(ptr(image) + 0x20d80);
    auto alloc = reinterpret_cast<Alloc>(ptr(image) + 0x2e858);
    clear_array = reinterpret_cast<Clear>(ptr(image) + 0x2b30);
    clear_grid = reinterpret_cast<Clear>(ptr(image) + 0x25450);
    std::array<Word, 64> t0{}, t1{}, t2{}, tl{}, tc{}, to{};
    t0[1] = ptr(reinterpret_cast<void*>(first)); t1[1] = ptr(reinterpret_cast<void*>(second));
    t2[1] = ptr(reinterpret_cast<void*>(grid)); tl[1] = ptr(reinterpret_cast<void*>(library));
    tc[1] = ptr(reinterpret_cast<void*>(config)); to[0xfc / 4] = ptr(reinterpret_cast<void*>(deleting));
    std::array<Word, 1> lib{ptr(tl.data())}, cfg{ptr(tc.data())};
    for (unsigned mask = 0; mask != 16; ++mask) {
        std::array<Word, 0x2ac / 4> state{};
        state.fill(0xabcddcba);
        owner = state.data(); event_count = 0;
        owner[0] = ptr(to.data()); owner[0x24 / 4] = ptr(t0.data()); owner[0x28 / 4] = 3;
        owner[0x38 / 4] = ptr(t1.data()); owner[0x3c / 4] = 3;
        owner[0x1b8 / 4] = ptr(t2.data()); owner[0x1c8 / 4] = 0x11223344;
        owner[0x1c4 / 4] = 0; owner[0x1c / 4] = 0;
        owner[0x20 / 4] = 0; owner[0x234 / 4] = 0;
        if (mask & 1) { void* slots = alloc(16); CHECK(slots); owner[0x1c4 / 4] = ptr(slots); }
        if (mask & 2) owner[0x1c / 4] = ptr(lib.data());
        if (mask & 4) { void* payload = alloc(16); CHECK(payload); owner[0x20 / 4] = ptr(payload); }
        if (mask & 8) owner[0x234 / 4] = ptr(cfg.data());
        auto expected_state = state;
        for (const Word offset : {0x28u, 0x3cu, 0x1bcu, 0x1c0u, 0x1c4u, 0x1cu, 0x20u, 0x234u}) {
            expected_state[offset / 4] = 0;
        }
        CHECK(call(owner) == 0);
        CHECK(state == expected_state);
        CHECK(owner[0x1c4 / 4] == 0 && owner[0x1c / 4] == 0 &&
              owner[0x20 / 4] == 0 && owner[0x234 / 4] == 0);
        std::array<Word, 6> expected{1, 2, 3, 0, 0, 0};
        unsigned count = 3;
        if (mask & 2) expected[count++] = 4;
        if (mask & 8) expected[count++] = 5;
        expected[count++] = 6;
        CHECK(event_count == count);
        for (unsigned i = 0; i != count; ++i) CHECK(events[i] == expected[i]);
    }
    std::puts("ArealMap+20d80: 16 presence combinations, callback order, slots and EAX passed");
    FreeLibrary(image);
}
