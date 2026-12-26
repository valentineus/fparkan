// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the GOG Control.dll and --vectors. Binary packets use stdin/stdout.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word none = 0xffffffff;
constexpr unsigned slots = 4, listener_count = 8;
using SlotIds = std::array<Word, slots>;

struct ListenerInput { Word ordinal, interface_id; };
struct Input {
    Word ordinal, outer_count, nested_count;
    Word rebind_on, rebind_slot, replacement, reenter_on;
    std::array<SlotIds, 2> lists;
    std::array<ListenerInput, listener_count> listeners;
};
struct Output {
    Word event_count, status;
    std::array<SlotIds, 2> lists;
    std::array<Word, 32> events;
};
static_assert(sizeof(Input) == 124 && sizeof(Output) == 168);

using Cleanup = void (__thiscall*)(Word*, Word);
struct Fixture;
struct Listener { Word* vtable; Fixture* fixture; Word id; };
struct Scene { Word* vtable; Fixture* fixture; };

struct Fixture {
    const Input& input;
    Output& output;
    Cleanup cleanup;
    std::array<Word, 0x20 / 4> owner{};
    std::array<Listener, listener_count> listeners{};
    std::array<std::array<Listener*, slots>, 2> lists{};
    unsigned depth = 0;
    bool rebound = false;
    bool reentered = false;

    void event(Word mark) {
        if (output.event_count == output.events.size()) std::abort();
        output.events[output.event_count++] = mark;
    }
};

static Word __stdcall scene_listeners(Scene* scene, Listener*** list) {
    auto& f = *scene->fixture;
    f.event(0x11af0000 | f.depth);
    const Word count = f.depth ? f.input.nested_count : f.input.outer_count;
    *list = count ? f.lists[f.depth].data() : nullptr;
    return count;
}

static Word __stdcall listener_ordinal(Listener* listener) {
    auto& f = *listener->fixture;
    f.event(0x40000000 | listener->id);
    if (!f.depth && !f.rebound && listener->id == f.input.rebind_on) {
        f.rebound = true;
        f.lists[0][f.input.rebind_slot] = &f.listeners[f.input.replacement];
    }
    return f.input.listeners[listener->id].ordinal;
}

static Word __fastcall listener_query(Listener* listener, Word iid, Listener** result) {
    if (iid != 0x16) std::abort();
    auto& f = *listener->fixture;
    f.event(0x16000000 | listener->id);
    const Word id = f.input.listeners[listener->id].interface_id;
    if (id == none) return 0;
    *result = &f.listeners[id];
    return 1;
}

static void __stdcall listener_release(Listener* listener) {
    auto& f = *listener->fixture;
    f.event(0x1c000000 | listener->id);
    if (!f.depth && !f.reentered && listener->id == f.input.reenter_on) {
        f.reentered = true;
        f.depth = 1;
        f.cleanup(f.owner.data(), f.input.ordinal);
        f.depth = 0;
    }
}

static bool valid_id(Word id) { return id < listener_count; }
static bool optional_id(Word id) { return id == none || valid_id(id); }

static bool run(Cleanup cleanup, const Input& input, Output& output) {
    if (input.outer_count > slots || input.nested_count > slots ||
        !optional_id(input.rebind_on) || input.rebind_slot >= slots ||
        !valid_id(input.replacement) || !optional_id(input.reenter_on)) return false;
    for (const auto& listener : input.listeners)
        if (!optional_id(listener.interface_id)) return false;
    for (const auto& list : input.lists)
        for (Word id : list)
            if (!valid_id(id)) return false;

    Fixture fixture{input, output, cleanup};
    std::array<Word, 7> scene_vtable{};
    scene_vtable[0x18 / 4] = reinterpret_cast<Word>(&scene_listeners);
    Scene scene{scene_vtable.data(), &fixture};
    fixture.owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    std::array<Word, 17> listener_vtable{};
    listener_vtable[0] = reinterpret_cast<Word>(&listener_query);
    listener_vtable[0x1c / 4] = reinterpret_cast<Word>(&listener_release);
    listener_vtable[0x40 / 4] = reinterpret_cast<Word>(&listener_ordinal);
    for (Word id = 0; id < fixture.listeners.size(); ++id)
        fixture.listeners[id] = Listener{listener_vtable.data(), &fixture, id};
    for (unsigned list = 0; list < fixture.lists.size(); ++list)
        for (unsigned i = 0; i < slots; ++i)
            fixture.lists[list][i] = &fixture.listeners[input.lists[list][i]];

    const auto owner_before = fixture.owner;
    const auto listeners_before = fixture.listeners;
    alignas(16) BYTE saved[512], before[512]{}, after[512]{};
    const unsigned short cw = 0x007f;
    unsigned short sw;
    __asm {
        fxsave saved
        fninit
        fldcw cw
        fld1
        fldpi
        fldz
        fld1
        fldpi
        fldz
        fld1
        fldpi
        fxsave before
    }
    cleanup(fixture.owner.data(), input.ordinal);
    __asm {
        fxsave after
        fnstsw sw
        fxrstor saved
    }
    output.status = sw;
    for (unsigned list = 0; list < fixture.lists.size(); ++list)
        for (unsigned i = 0; i < slots; ++i)
            output.lists[list][i] = fixture.lists[list][i]->id;
    return fixture.owner == owner_before && fixture.depth == 0 &&
        std::memcmp(before, after, sizeof(before)) == 0 &&
        std::memcmp(fixture.listeners.data(), listeners_before.data(), sizeof(listeners_before)) == 0;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--vectors") != 0) return 2;
    const auto image = reinterpret_cast<const BYTE*>(map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e}));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    const auto cleanup = reinterpret_cast<Cleanup>(image + 0x11af0);
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(cleanup, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
