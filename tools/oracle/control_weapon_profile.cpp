// Control.dll 0x296f0, the +0x94/+0x98 writes after the BULL interface returns.
// The world factory and deletion boundary are redirected to a single native
// BULL constructor/destructor. Other callbacks isolate the profile reads.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <io.h>
#include <fcntl.h>

using Word = std::uint32_t;
using Load = void (__thiscall*)(void*);
using Profile = std::array<Word, 27>;
static_assert(sizeof(void*) == 4);

template<class T> static T read(const void* p, unsigned at) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(p) + at, sizeof(value));
    return value;
}
template<class T> static void write(void* p, unsigned at, T value) {
    std::memcpy(static_cast<BYTE*>(p) + at, &value, sizeof(value));
}

struct Interface { const Word* vtable; };
static Profile profile;
alignas(16) static std::array<BYTE, 0x670> native_bull;
static std::array<Word, 8> object_methods;
static std::array<Word, 8> bull_methods;
using Constructor = void* (__thiscall*)(void*, void*, Word);
using Destructor = void* (__thiscall*)(void*, Word);
using Query = Word (__fastcall*)(Interface*, Word, Interface**);
static Constructor construct_bull;
static Destructor destroy_bull;
static const Word* original_object_vtable;
static const Word* original_bull_vtable;
static bool bull_alive;
static bool factory_miss;
using NativeProperty = Word (__stdcall*)(void*, Word, Word*);
static NativeProperty native_property;
static std::array<Word, 7> events;
static unsigned count;
[[noreturn]] static void fail(const char* label, Word value) {
    std::fprintf(stderr, "%s: %08x, event %u\n", label, value, count);
    std::fflush(stderr);
    std::abort();
}
static void event(Word value) {
    if (count >= events.size()) fail("event overflow", value);
    events[count++] = value;
}
static Word __fastcall query(Interface* self, Word iid, Interface** out) {
    if (self != reinterpret_cast<Interface*>(native_bull.data() + 0x14) || !bull_alive)
        fail("query receiver", reinterpret_cast<Word>(self));
    event(iid);
    if (iid == 0x16) {
        const auto original_query = reinterpret_cast<Query>(original_object_vtable[0]);
        if (original_query(self, iid, out) != 1 ||
            *out != reinterpret_cast<Interface*>(native_bull.data() + 4)) fail("BULL interface", iid);
        return 1;
    }
    if (iid == 0x204) return 0;
    fail("query iid", iid);
}
static Word __stdcall property(Interface* self, Word selector, Word* out) {
    if (self != reinterpret_cast<Interface*>(native_bull.data() + 4) || !bull_alive)
        fail("property receiver", reinterpret_cast<Word>(self));
    event(selector);
    if (selector == 0x11) {
        if (out[1] != 0) fail("property second word", out[1]);
        write(native_bull.data(), 0x46c, reinterpret_cast<Word>(profile.data()));
        const auto result = native_property(self, selector, out);
        if (out[0] != reinterpret_cast<Word>(profile.data()) || out[1] != 0)
            fail("BULL profile output", out[1]);
        return result;
    }
    if (selector == 0x35 || selector == 0xa5) return 0;
    fail("property selector", selector);
}
static void* __stdcall create(Word kind, const char* archive, const char* name,
                              Word zero, Word sentinel, Word* out, Word flags) {
    if (kind != 9 || std::strcmp(archive, "objects.rlb") || std::strcmp(name, "fixture") ||
        zero || sentinel != 0xffffffff || !out || flags) fail("create arguments", kind);
    if (bull_alive) fail("second BULL owner", kind);
    event(kind);
    if (factory_miss) return nullptr;
    native_bull.fill(0);
    if (construct_bull(native_bull.data(), nullptr, 0) != native_bull.data()) fail("BULL constructor", 0);
    auto* object = reinterpret_cast<Interface*>(native_bull.data() + 0x14);
    auto* bull = reinterpret_cast<Interface*>(native_bull.data() + 4);
    original_object_vtable = object->vtable;
    original_bull_vtable = bull->vtable;
    if (original_object_vtable[0] == 0 || original_bull_vtable[5] != reinterpret_cast<Word>(native_property))
        fail("BULL vtable", 0);
    if (read<const Word*>(native_bull.data(), 0)[0x54 / 4] != reinterpret_cast<Word>(destroy_bull))
        fail("BULL destructor", 0);
    std::memcpy(object_methods.data(), original_object_vtable, sizeof(object_methods));
    std::memcpy(bull_methods.data(), original_bull_vtable, sizeof(bull_methods));
    object_methods[0] = reinterpret_cast<Word>(query);
    bull_methods[5] = reinterpret_cast<Word>(property);
    object->vtable = object_methods.data();
    bull->vtable = bull_methods.data();
    bull_alive = true;
    return object;
}
static void __stdcall destroy(void* p, Word flags) {
    auto* object = reinterpret_cast<Interface*>(native_bull.data() + 0x14);
    if (p != object || flags != 1 || !bull_alive) fail("destroy arguments", flags);
    event(0xffffffff);
    object->vtable = original_object_vtable;
    reinterpret_cast<Interface*>(native_bull.data() + 4)->vtable = original_bull_vtable;
    // Storage belongs to the fixture. Run the original destructor without
    // asking the DLL's allocator to release that storage.
    destroy_bull(native_bull.data(), 0);
    bull_alive = false;
}

// Patch only the two calls in this process's checked image, and restore them.
struct CallPatch {
    BYTE* site;
    std::array<BYTE, 5> saved;
    bool set(BYTE* at, BYTE* expected, const void* replacement) {
        site = at;
        if (*site != 0xe8 || site + 5 + read<std::int32_t>(site, 1) != expected) return false;
        std::memcpy(saved.data(), site, saved.size());
        return write_call(replacement);
    }
    bool write_call(const void* target) {
        DWORD old, ignored;
        if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &old)) return false;
        const auto delta = static_cast<std::int32_t>(
            reinterpret_cast<std::uintptr_t>(target) - reinterpret_cast<std::uintptr_t>(site + 5));
        site[0] = 0xe8;
        std::memcpy(site + 1, &delta, 4);
        FlushInstructionCache(GetCurrentProcess(), site, 5);
        return VirtualProtect(site, 5, old, &ignored) != 0;
    }
    bool restore() {
        DWORD old, ignored;
        if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &old)) return false;
        std::memcpy(site, saved.data(), saved.size());
        FlushInstructionCache(GetCurrentProcess(), site, 5);
        return VirtualProtect(site, 5, old, &ignored) != 0;
    }
};

static bool run(BYTE* dll, Load load, const std::array<Word, 4>& settings, std::array<Word, 3>& output) {
    alignas(16) std::array<BYTE, 0x184> device{};
    write(device.data(), 0, dll + 0x3cbd8);
    write(device.data(), 0x3c, Word{1});
    std::memcpy(device.data() + 0x130, "objects.rlb", sizeof("objects.rlb"));
    std::memcpy(device.data() + 0x150, "fixture", sizeof("fixture"));
    write(device.data(), 0x94, settings[0]);
    write(device.data(), 0x98, settings[1]);
    write(device.data(), 0xfc, settings[2]);
    factory_miss = settings[3] != 0;
    count = 0;
    alignas(16) BYTE host[512];
    const WORD cw = 0x007f;
    __asm fxsave host
    __asm fninit
    __asm fldcw cw
    load(device.data());
    __asm fxrstor host
    constexpr std::array<Word, 7> expected{9, 0x16, 0x11, 0x35, 0xa5, 0x204, 0xffffffff};
    if (read<Word>(device.data(), 0x11c) != 2) return false;
    if (bull_alive) return false;
    if (factory_miss) {
        if (count != 1 || events[0] != 9 || read<Word>(device.data(), 0x94) != settings[0] ||
            read<Word>(device.data(), 0x98) != settings[1] || read<Word>(device.data(), 0xfc) != settings[2])
            return false;
    } else {
        if (count != expected.size() || events != expected) return false;
        for (unsigned i = 0; i < profile.size(); ++i)
            if (read<Word>(device.data(), 0x9c + 4 * i) != profile[i]) return false;
    }
    output = {read<Word>(device.data(), 0x94), read<Word>(device.data(), 0x98),
              read<Word>(device.data(), 0xfc)};
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 1;
    const auto module = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
    if (!module) return 2;
    auto* dll = reinterpret_cast<BYTE*>(module);
    const auto* vtable = reinterpret_cast<const Word*>(dll + 0x3cbd8);
    if (vtable[0x04 / 4] != reinterpret_cast<Word>(dll + 0x296f0)) return 3;
    const auto* bull_table = reinterpret_cast<const Word*>(dll + 0x3d254);
    if (bull_table[0x14 / 4] != reinterpret_cast<Word>(dll + 0x31af0)) return 3;
    native_property = reinterpret_cast<NativeProperty>(dll + 0x31af0);
    construct_bull = reinterpret_cast<Constructor>(dll + 0x31490);
    destroy_bull = reinterpret_cast<Destructor>(dll + 0x7380);
    // The two lazily initialized dispatcher flags have no effect on this
    // selector's static jump tables. Avoid registering CRT exit callbacks in
    // the image mapped without imports.
    dll[0x434a0] = 3;
    CallPatch create_patch{}, destroy_patch{};
    if (!create_patch.set(dll + 0x29752, dll + 0x32d62, reinterpret_cast<void*>(create)) ||
        !destroy_patch.set(dll + 0x2990d, dll + 0x32d5c, reinterpret_cast<void*>(destroy))) return 4;
    int result = 0;
    for (;;) {
        std::array<Word, 4> settings;
        const auto bytes = std::fread(profile.data(), 1, sizeof(profile), stdin);
        if (!bytes && std::feof(stdin)) break;
        std::array<Word, 3> out{};
        if (bytes != sizeof(profile) || std::fread(settings.data(), 1, sizeof(settings), stdin) != sizeof(settings) ||
            !run(dll, reinterpret_cast<Load>(dll + 0x296f0), settings, out) ||
            std::fwrite(out.data(), 1, sizeof(out), stdout) != sizeof(out)) { result = 5; break; }
    }
    if (!destroy_patch.restore() || !create_patch.restore()) return 6;
    FreeLibrary(module);
    return result == 0 && std::fflush(stdout) == 0 ? 0 : 5;
}
