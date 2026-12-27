// SHA-checked x86 oracle for Control.dll +0x1ce00 and +0x2fd80.
// The scene's query and GetQueue are intercepted. The real Control vtables,
// dispatch instructions and secondary QueryInterface remain in use.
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
using State = std::array<Word, 7>;
struct Request {
    Word op, message, arg, id, outer, mutate, writes, succeeds, external;
    std::array<Word, 4> initial;
    std::array<Word, 3> values;
    Word queue;
};
struct Event { Word kind, receiver, id, out; State state; };
struct Response { Word eax, count; State state; Word external; std::array<Event, 4> events; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 17 * 4 && sizeof(Response) == 54 * 4);

static constexpr Word Object = 0x30000, A = 0x40000, B = 0x50000;
static constexpr Word Image = 0x10000000, Alternate = Image + 0x3c200;
static BYTE* image;
static Request input;
static Response output;
static State object;
static std::array<Word, 1> scene_a, scene_b, alternate;
static Word scene_table;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalized_scene(Word p) {
    if (!p) return 0;
    if (p == ptr(scene_a.data())) return A;
    if (p == ptr(scene_b.data())) return B;
    std::abort();
}
static State snapshot() {
    State s = object;
    if (s[0] == ptr(image + 0x3c178)) s[0] = Image + 0x3c178;
    else { check(s[0] == ptr(alternate.data())); s[0] = Alternate; }
    check(s[1] == ptr(image + 0x3c170));
    s[1] = Image + 0x3c170;
    s[2] = normalized_scene(s[2]);
    return s;
}
static void event(Word kind, Word receiver, Word id, Word out) {
    check(output.count < output.events.size());
    output.events[output.count++] = {kind, receiver, id, out, snapshot()};
}
static Word __fastcall scene_query(Word* self, Word id, Word* out) {
    const Word target = normalized_scene(ptr(self));
    Word index = 0xff;
    for (Word i = 0; i < 7; ++i) if (out == &object[i]) index = i;
    event(1, target, id, index);
    const Word which = id == 0x17 ? 1 : id == 0x11 ? 2 : 0;
    if (output.count == 1) {
        if (input.mutate & 1) object[0] = ptr(alternate.data());
        if (input.mutate & 2) object[2] = ptr(scene_b.data());
    }
    if (input.writes & (1 << which)) *out = input.values[which];
    return (input.succeeds >> which) & 1;
}
static Word __cdecl get_queue() {
    event(2, 0, 0, 0);
    return input.queue;
}
static bool run() {
    if (input.op > 1 || input.outer > 2) return false;
    output = {};
    object = {ptr(image + 0x3c178), ptr(image + 0x3c170),
              input.outer == 1 ? ptr(scene_a.data()) : input.outer == 2 ? ptr(scene_b.data()) : 0,
              input.initial[0], input.initial[1], input.initial[2], input.initial[3]};
    Word external = input.external, result = 0;
    if (input.op == 0) {
        const Word self = ptr(object.data()), msg = input.message, arg = input.arg;
        const Word entry = object[0];
        void* proc = image + 0x1ce00;
        __asm {
            push arg
            mov ecx, self
            mov edx, msg
            mov eax, entry
            call dword ptr [proc]
            mov result, eax
        }
        if (msg != 4) { check(result == entry); result = Image + 0x3c178; }
    } else {
        using Query = Word(__fastcall*)(Word*, Word, Word*);
        result = reinterpret_cast<Query>(image + 0x2fd80)(object.data(), input.id, &external);
        if (!input.outer && result && external == ptr(object.data())) external = Object;
    }
    output.eax = result;
    output.state = snapshot();
    output.external = external;
    return true;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    check(*reinterpret_cast<Word*>(image + 0x3c178) == ptr(image + 0x2fd80));
    check(*reinterpret_cast<Word*>(image + 0x3c180) == ptr(image + 0x1ce00));
    check(*reinterpret_cast<Word*>(image + 0x3c170) == ptr(image + 0x1cdb0));
    scene_table = reinterpret_cast<Word>(scene_query);
    scene_a[0] = scene_b[0] = ptr(&scene_table);
    alternate[0] = ptr(image + 0x2fd80);
    DWORD old{}, ignored{};
    check(VirtualProtect(image + 0x3b0e0, 4, PAGE_READWRITE, &old) != 0);
    *reinterpret_cast<Word*>(image + 0x3b0e0) = reinterpret_cast<Word>(get_queue);
    check(VirtualProtect(image + 0x3b0e0, 4, old, &ignored) != 0);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return std::fflush(stdout) ? 6 : 0;
}
