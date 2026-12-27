// Exercise CreateSystemArealMap with isolated callees in a private GOG image.
// Build as x86 with /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool value, int line) {
    if (!value) { std::fprintf(stderr, "factory check at %d\n", line); std::abort(); }
}
#define CHECK(x) check((x), __LINE__)

static Word allocation, constructed, loaded, image, fault_stage, text_index;
alignas(4) static std::array<BYTE, 0x108> exception_object;
static unsigned event_count;
static std::array<std::array<Word, 4>, 16> events;
static void event(Word a, Word b, Word c, Word d) {
    CHECK(event_count < events.size());
    events[event_count++] = {a, b, c, d};
}
static void* __cdecl allocate(Word bytes) {
    event(0x14470, bytes, 0, 0);
    return reinterpret_cast<void*>(allocation);
}
[[noreturn]] static void throw_mexception() {
    using Construct = Word (__thiscall*)(void*, Word, const char*);
    using Throw = void (__stdcall*)(void*, const void*);
    const auto init = reinterpret_cast<Construct>(image + 0x2c950);
    const auto raise = reinterpret_cast<Throw>(image + 0x2e20a);
    CHECK(init(exception_object.data(), 7, "native factory") == ptr(exception_object.data()));
    raise(exception_object.data(), reinterpret_cast<const void*>(image + 0x3a53c));
    std::abort();
}
static Word __fastcall construct(Word owner, Word, Word scene) {
    event(0x14489, owner, scene, 0);
    if (fault_stage == 1) throw_mexception();
    return constructed;
}
static Word __fastcall load(Word owner, Word, Word mode, Word name) {
    event(0x144a2, owner, mode, name);
    if (fault_stage == 2) throw_mexception();
    return loaded;
}
static void __stdcall error(Word message) {
    event(0x144b0, message - image + 0x10000000, 0, 0);
}
static void __cdecl delete_raw(void* owner) {
    event(0x37b99, ptr(owner), 0, 0);
}
static void __fastcall reset_log(Word receiver, Word) {
    CHECK(receiver == image + 0x43420);
    event(0x2ce40, 0, 0, 0);
    using Reset = void (__fastcall*)(Word);
    reinterpret_cast<Reset>(image + 0x2ce40)(receiver);
}
static Word __fastcall open_log(Word receiver, Word, Word argument) {
    CHECK(receiver == image + 0x43420 && argument == 0);
    event(0x2d360, 0, 0, 0);
    return receiver;
}
static Word __fastcall text_log(Word stream, Word, Word text) {
    CHECK(stream == image + 0x43420 && text_index < 5);
    const char* const s = reinterpret_cast<const char*>(text);
    switch (text_index) {
    case 0: CHECK(text == image + 0x3d988); break;
    case 1: CHECK(text == image + 0x3d9c0); break;
    case 2: CHECK(std::strcmp(s, "Exception No. 7 catched") == 0); break;
    case 3: CHECK(text == image + 0x3d9d2); break;
    case 4: CHECK(std::strcmp(s, "Saving failed... : \"native factory\"") == 0); break;
    }
    event(0x2ced0, text_index++, 0, 0);
    return stream;
}
static void __fastcall destroy_exception(Word object, Word) {
    event(0x2ca00, 0, 0, 0);
    using Destroy = void (__fastcall*)(Word);
    reinterpret_cast<Destroy>(image + 0x2ca00)(object);
}
struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch patch(Word site, Word target, Word replacement) {
    auto* at = reinterpret_cast<BYTE*>(image + site);
    Patch saved{at, {}};
    std::memcpy(saved.old.data(), at, 5);
    Word relative = 0;
    std::memcpy(&relative, at + 1, 4);
    CHECK(at[0] == 0xe8 && ptr(at + 5) + relative == image + target);
    DWORD protection = 0, ignored = 0;
    CHECK(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection));
    relative = replacement - ptr(at + 5);
    std::memcpy(at + 1, &relative, 4);
    FlushInstructionCache(GetCurrentProcess(), at, 5);
    CHECK(VirtualProtect(at, 5, protection, &ignored));
    return saved;
}
static void restore(const Patch& p) {
    DWORD protection = 0, ignored = 0;
    CHECK(VirtualProtect(p.at, 5, PAGE_EXECUTE_READWRITE, &protection));
    std::memcpy(p.at, p.old.data(), 5);
    FlushInstructionCache(GetCurrentProcess(), p.at, 5);
    CHECK(VirtualProtect(p.at, 5, protection, &ignored));
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 3;
    image = ptr(module);
    const std::array<Patch, 14> patches = {
        patch(0x14470, 0x2e244, ptr(reinterpret_cast<void*>(&allocate))),
        patch(0x14489, 0x1cfb0, ptr(reinterpret_cast<void*>(&construct))),
        patch(0x144a2, 0x1e0d0, ptr(reinterpret_cast<void*>(&load))),
        patch(0x144b0, 0x2c900, ptr(reinterpret_cast<void*>(&error))),
        patch(0x37b99, 0x2e1ce, ptr(reinterpret_cast<void*>(&delete_raw))),
        patch(0x144f5, 0x2ce40, ptr(reinterpret_cast<void*>(&reset_log))),
        patch(0x14506, 0x2d360, ptr(reinterpret_cast<void*>(&open_log))),
        patch(0x1450d, 0x2ced0, ptr(reinterpret_cast<void*>(&text_log))),
        patch(0x14531, 0x2d360, ptr(reinterpret_cast<void*>(&open_log))),
        patch(0x14538, 0x2ced0, ptr(reinterpret_cast<void*>(&text_log))),
        patch(0x1453f, 0x2ced0, ptr(reinterpret_cast<void*>(&text_log))),
        patch(0x14546, 0x2ced0, ptr(reinterpret_cast<void*>(&text_log))),
        patch(0x1454d, 0x2ced0, ptr(reinterpret_cast<void*>(&text_log))),
        patch(0x1455c, 0x2ca00, ptr(reinterpret_cast<void*>(&destroy_exception)))};
    using Factory = Word (__stdcall*)(Word, Word, Word);
    const auto factory = reinterpret_cast<Factory>(image + 0x14440);
    for (unsigned variant = 0; variant != 3; ++variant) {
        allocation = variant == 0 ? 0 : 0x2000;
        constructed = variant == 0 ? 0 : variant == 1 ? 0x2000 : 0x3000;
        for (Word result : {0u, 1u, 0xffffffffu}) {
            loaded = result; event_count = 0; fault_stage = 0;
            CHECK(factory(7, 0x5000, 0x6000) == (constructed ? constructed + 8 : 0));
            unsigned i = 0;
            CHECK((events[i++] == std::array<Word, 4>{0x14470, 0x2ac, 0, 0}));
            if (allocation) CHECK((events[i++] == std::array<Word, 4>{0x14489, allocation, 0x6000, 0}));
            CHECK((events[i++] == std::array<Word, 4>{0x144a2, constructed, 7, 0x5000}));
            if (!loaded) CHECK((events[i++] == std::array<Word, 4>{0x144b0, 0x1003d970, 0, 0}));
            CHECK(i == event_count);
        }
    }
    for (fault_stage = 1; fault_stage <= 2; ++fault_stage) {
        allocation = constructed = 0x2000; loaded = 1; event_count = text_index = 0;
        CHECK(factory(7, 0x5000, 0x6000) == 0);
        unsigned i = 0;
        CHECK((events[i++] == std::array<Word, 4>{0x14470, 0x2ac, 0, 0}));
        CHECK((events[i++] == std::array<Word, 4>{0x14489, 0x2000, 0x6000, 0}));
        if (fault_stage == 1) {
            CHECK((events[i++] == std::array<Word, 4>{0x37b99, 0x2000, 0, 0}));
        } else {
            CHECK((events[i++] == std::array<Word, 4>{0x144a2, 0x2000, 7, 0x5000}));
        }
        CHECK((events[i++] == std::array<Word, 4>{0x2ce40, 0, 0, 0}));
        CHECK((events[i++] == std::array<Word, 4>{0x2d360, 0, 0, 0}));
        CHECK((events[i++] == std::array<Word, 4>{0x2ced0, 0, 0, 0}));
        CHECK((events[i++] == std::array<Word, 4>{0x2d360, 0, 0, 0}));
        for (Word n = 1; n < 5; ++n)
            CHECK((events[i++] == std::array<Word, 4>{0x2ced0, n, 0, 0}));
        CHECK((events[i++] == std::array<Word, 4>{0x2ca00, 0, 0, 0}));
        CHECK(i == event_count && text_index == 5);
    }
    for (auto it = patches.rbegin(); it != patches.rend(); ++it) restore(*it);
    std::puts("ArealMap+14440: 9 allocation/load paths and 2 MException paths passed");
    return FreeLibrary(module) ? 0 : 4;
}
