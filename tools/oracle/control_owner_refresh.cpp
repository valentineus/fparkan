// SHA-checked x86 fixture for Control.dll +0x7830, message 4 with nonzero argument.
// Only the mapped image in this process is patched at nested call boundaries.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Record = std::array<Word, 40>;
struct Event { Word kind, argument, now, clock, index, length; };
struct Stack { Word status, tags; std::array<std::array<BYTE, 10>, 8> st; };
struct Image { Word control, status, tags, pointers[4]; std::array<std::array<BYTE, 10>, 8> st; };
struct Packet {
    Word flags, argument;
    std::array<Word, 0x5c4 / 4> owner;
    std::array<Word, 16> matrix, backing_a, backing_b;
    std::array<Record, 3> records;
    Stack stack;
    Word event_count;
    std::array<Event, 24> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108 && sizeof(Event) == 24);
static_assert(sizeof(Packet) == (2 + 0x5c4 / 4 + 16 * 3 + 40 * 3 + 22 + 1 + 24 * 6) * 4);
static constexpr Word OWNER = 0x10000000, SCENE = 0x20000000, MATRIX = 0x21000000,
    BACKING_A = 0x22000000, BACKING_B = 0x23000000, RECORDS = 0x24000000, NOTIFY = 0x25000000;
static Packet* active;
static bool valid;
static void* notification;

static void record(Word kind, Word argument) {
    if (active->event_count >= active->events.size()) { valid = false; return; }
    const auto& o = active->owner;
    active->events[active->event_count++] = {kind, argument, o[0xe4 / 4], o[0xdc / 4], o[0xfc / 4], o[0x370 / 4]};
}
static void __stdcall scene_query(void* self, Word selector, Word** output) {
    if (self == nullptr || selector != 2 || output == nullptr) { valid = false; return; }
    record(0x7a45, selector);
    *output = (active->flags & 1) ? active->owner.data() + 0x2a0 / 4 : active->matrix.data();
}
static void __fastcall notify(void* self, Word flags) {
    if (self == nullptr) valid = false;
    record(0x7bd0, flags);
}
static void __fastcall seed(Word* owner, void*, Word clock) {
    if (owner != active->owner.data()) valid = false;
    record(0x2dbd0, clock);
}
static void __fastcall devices(Word* owner, void*) {
    if (owner != active->owner.data()) valid = false;
    record(0x2dc20, 0);
    if (active->flags & 0x10) {
        const Word value = 0x3f800000;
        __asm { fld dword ptr [value] }
    }
}
static void __fastcall scale(Word* owner, void*) {
    if (owner != active->owner.data()) valid = false;
    record(0x9ee0, 0);
    if (active->flags & 4) owner[0xfc / 4] = (owner[0xfc / 4] + 1) % 4;
}
static void __fastcall supports(Word* owner, void*) {
    if (owner != active->owner.data()) valid = false;
    record(0x19df0, 0);
    if (active->flags & 8) owner[0x34 / 4] = owner[0x34 / 4] ? 0 : reinterpret_cast<Word>(notification);
}
static void __fastcall setup(Word* owner, void*) {
    if (owner != active->owner.data()) valid = false;
    record(0x9950, 0);
}
static void __fastcall effects(Word* owner, void*, Word argument) {
    if (owner != active->owner.data()) valid = false;
    record(0x2800, argument);
}
static Word* __cdecl allocate(Word bytes) {
    record(0x32ded, bytes);
    if ((active->flags & 2) || bytes > sizeof(active->backing_b)) return nullptr;
    return active->backing_b.data();
}
static void __cdecl release(Word* ptr) {
    if (ptr != active->backing_a.data() && ptr != active->backing_b.data()) valid = false;
    record(0x32de2, ptr == active->backing_a.data() ? BACKING_A : BACKING_B);
}
static bool patch_call(BYTE* image, Word rva, void* destination) {
    auto* site = image + rva;
    if (site[0] != 0xe8) return false;
    const auto displacement = static_cast<Word>(reinterpret_cast<std::uintptr_t>(destination) -
                                                reinterpret_cast<std::uintptr_t>(site + 5));
    std::memcpy(site + 1, &displacement, 4);
    return true;
}
static bool run(BYTE* image, Packet& p) {
    if (!p.argument || p.owner[0x370 / 4] > 8 || p.owner[0x374 / 4] > 16 ||
        p.owner[0xfc / 4] > 3 || p.owner[0x394 / 4] > 3 ||
        p.owner[0x1c / 4] != SCENE || p.owner[0x34 / 4] > 1 ||
        p.owner[0x36c / 4] != BACKING_A || p.owner[0x39c / 4] != RECORDS) return false;
    active = &p; valid = true;
    p.event_count = 0; p.events.fill({});
    const void* scene_table[9]{}; scene_table[8] = reinterpret_cast<void*>(scene_query);
    const void* notify_table[6]{}; notify_table[5] = reinterpret_cast<void*>(notify);
    const void* scene_object = scene_table;
    const void* notify_object = notify_table;
    notification = &notify_object;
    p.owner[0x1c / 4] = reinterpret_cast<Word>(&scene_object);
    if (p.owner[0x34 / 4]) p.owner[0x34 / 4] = reinterpret_cast<Word>(&notify_object);
    p.owner[0x36c / 4] = reinterpret_cast<Word>(p.backing_a.data());
    p.owner[0x39c / 4] = reinterpret_cast<Word>(p.records.data());
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status; before.tags = p.stack.tags; before.st = p.stack.st;
    alignas(16) BYTE saved_host[512];
    __asm { fxsave saved_host }
    __asm { frstor before }
    void* entry = image + 0x7830;
    Word* owner = p.owner.data();
    const Word argument = p.argument;
    __asm {
        push argument
        mov edx, 4
        mov ecx, owner
        call dword ptr [entry]
    }
    __asm { fnsave after }
    __asm { fxrstor saved_host }
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff; p.stack.st = after.st;
    p.owner[0x1c / 4] = SCENE;
    if (p.owner[0x34 / 4] == reinterpret_cast<Word>(&notify_object))
        p.owner[0x34 / 4] = 1;
    else if (p.owner[0x34 / 4] != 0) valid = false;
    if (p.owner[0x36c / 4] == reinterpret_cast<Word>(p.backing_a.data())) p.owner[0x36c / 4] = BACKING_A;
    else if (p.owner[0x36c / 4] == reinterpret_cast<Word>(p.backing_b.data())) p.owner[0x36c / 4] = BACKING_B;
    else valid = false;
    p.owner[0x39c / 4] = RECORDS;
    active = nullptr;
    return valid;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    const std::array<std::pair<Word, void*>, 8> calls = {{{
        0x7ab8, reinterpret_cast<void*>(seed)}, {0x7abf, reinterpret_cast<void*>(devices)},
        {0x7ac6, reinterpret_cast<void*>(scale)}, {0x7b02, reinterpret_cast<void*>(allocate)},
        {0x7b35, reinterpret_cast<void*>(release)}, {0x7b99, reinterpret_cast<void*>(supports)},
        {0x7ba0, reinterpret_cast<void*>(setup)}, {0x7bae, reinterpret_cast<void*>(effects)}}};
    DWORD protection, ignored;
    if (!VirtualProtect(image + 0x7ab8, 0x104, PAGE_EXECUTE_READWRITE, &protection)) return 7;
    bool patched = true;
    for (const auto& call : calls) patched = patch_call(image, call.first, call.second) && patched;
    // The two copies of +19df0 share the same callback.
    patched = patch_call(image, 0x7bb7, reinterpret_cast<void*>(supports)) && patched;
    FlushInstructionCache(GetCurrentProcess(), image + 0x7ab8, 0x104);
    VirtualProtect(image + 0x7ab8, 0x104, protection, &ignored);
    if (!patched) return 8;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(packet) || !run(image, packet)) return 4;
        if (std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
