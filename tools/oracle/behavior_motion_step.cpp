// SHA-checked x86 fixture for Behavior.dll +0x1fc00. All virtual receivers
// belong to this process. Packet identities are restored before output.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>
#include <xmmintrin.h>

using Word = std::uint32_t;
struct Stack { Word status, tags; std::array<std::array<BYTE, 10>, 8> st; };
struct Image { Word control, status, tags, pointers[4]; std::array<std::array<BYTE, 10>, 8> st; };
struct Event { Word kind, a, b, c, d, e, f, g; };
struct Packet {
    Word flags, argument, owner_value, status, target, interface_value;
    std::array<Word, 79> state;
    std::array<Word, 0x62c / 4> root;
    std::array<Word, 6> source;
    std::array<Word, 12> scene, matrix11, matrix12;
    std::array<Word, 3> velocity;
    Word elapsed;
    std::array<Word, 3> position;
    Stack stack;
    Word mxcsr, cell, errno_word, count;
    std::array<Event, 32> events;
};
static_assert(sizeof(Packet) == 811 * 4 && sizeof(Image) == 108);

static Packet* active;
static bool valid;
static void record(Word kind, Word a = 0, Word b = 0, Word c = 0, Word d = 0,
                   Word e = 0, Word f = 0, Word g = 0) {
    if (active->count >= active->events.size()) { valid = false; return; }
    active->events[active->count++] = {kind, a, b, c, d, e, f, g};
}
struct Object { const void** table; };
static Object scene, physics, owner, pose, link, status_object, target_object;
static constexpr Word SCENE = 0x200000, PHYSICS = 0x300000, OWNER = 0x400000, LINK = 0x700000;
static Word identity(const void* p) {
    if (p == &scene) return SCENE;
    if (p == &link) return LINK;
    valid = false;
    return 0;
}
static Word __fastcall query(void* self, Word iid, Object** output) {
    record(1, identity(self), iid);
    *output = nullptr;
    if (self == &scene && iid == 0x0a && (active->flags & 1)) *output = &pose;
    if (self == &link && iid == 0x10 && (active->flags & 4)) *output = &status_object;
    if (self == &link && iid == 0x303 && (active->flags & 16)) *output = &target_object;
    return *output != nullptr;
}
static void __stdcall matrix(void* self, Word kind, const Word** output) {
    if (self != &pose || (kind != 0x11 && kind != 0x12)) valid = false;
    record(2, kind);
    *output = kind == 0x11 ? active->matrix11.data() : active->matrix12.data();
}
static void __stdcall scene_sample(void* self, Word kind, const Word** output) {
    if (self != &scene || kind != 2) valid = false;
    record(3, kind);
    *output = active->scene.data();
}
static void __fastcall transform(Word* vector, void*) {
    record(4, vector[0], vector[1], vector[2]);
    if (active->flags & 128) vector[0] ^= 0x80000000u;
}
static void __stdcall physics_sample(void* self, Word kind, const Word** output) {
    if (self != &physics || (kind != 0x27 && kind != 0x65)) valid = false;
    record(5, kind);
    *output = kind == 0x27 ? active->velocity.data() : &active->elapsed;
}
static Word __stdcall owner_value(void* self) {
    if (self != &owner) valid = false;
    record(6);
    return active->owner_value;
}
static Object* __stdcall scene_link(void* self) {
    if (self != &scene) valid = false;
    record(7);
    return (active->flags & 2) ? &link : nullptr;
}
static Word __stdcall interface_status(void* self) {
    if (self != &status_object) valid = false;
    record(8);
    return active->status;
}
static Word __stdcall scene_target(void* self) {
    if (self != &scene) valid = false;
    record(9);
    return active->target;
}
static Word __stdcall interface_value(void* self, Word* position, Word target) {
    if (self != &target_object) valid = false;
    record(10, target, position[0], position[1], position[2]);
    if (active->flags & 32) std::memcpy(position, active->position.data(), 12);
    return active->interface_value;
}
static void __fastcall transition(Word* receiver, void*, Word a, Word b) {
    if (receiver != active->state.data() + 0x2c / 4 || a != 0 || b != 1) valid = false;
    record(11, a, b);
    if (active->flags & 64) active->state[0x30 / 4] = 0;
}
static void __stdcall command14(void* self, Word* command) {
    if (self != &physics) valid = false;
    record(12, 0x14, command[0], command[1], command[2]);
}
static void __stdcall command10(void* self, Word* command) {
    if (self != &physics) valid = false;
    record(12, 0x10, command[0], command[1], command[2]);
}

static bool run(BYTE* behavior, BYTE* ngi, Packet& packet) {
    active = &packet; valid = true;
    packet.count = 0; packet.events.fill({});
    if ((packet.mxcsr & ~0x3fu) != 0x1f80 && (packet.mxcsr & ~0x3fu) != 0x9f80) return false;
    const Word saved_root = packet.state[0x24 / 4], saved_source = packet.state[0x38 / 4];
    const Word saved_transition = packet.state[0x2c / 4];
    const Word saved_scene = packet.root[0x5c / 4], saved_physics = packet.root[0x64 / 4];
    const Word saved_owner = packet.root[0x34 / 4];
    static const void* scene_table[17], *physics_table[14], *owner_table[15], *pose_table[14];
    static const void* link_table[1], *status_table[13], *target_table[28], *transition_table[6], *fast[14];
    scene_table[0] = reinterpret_cast<void*>(query); scene_table[3] = reinterpret_cast<void*>(scene_link);
    scene_table[8] = reinterpret_cast<void*>(scene_sample); scene_table[16] = reinterpret_cast<void*>(scene_target);
    physics_table[4] = reinterpret_cast<void*>(command10); physics_table[5] = reinterpret_cast<void*>(command14);
    physics_table[13] = reinterpret_cast<void*>(physics_sample); owner_table[14] = reinterpret_cast<void*>(owner_value);
    pose_table[13] = reinterpret_cast<void*>(matrix); link_table[0] = reinterpret_cast<void*>(query);
    status_table[12] = reinterpret_cast<void*>(interface_status); target_table[27] = reinterpret_cast<void*>(interface_value);
    transition_table[5] = reinterpret_cast<void*>(transition);
    fast[11] = ngi + 0x1d6d0; fast[13] = reinterpret_cast<void*>(transform);
    scene = {scene_table}; physics = {physics_table}; owner = {owner_table}; pose = {pose_table};
    link = {link_table}; status_object = {status_table}; target_object = {target_table};
    packet.state[0x24 / 4] = reinterpret_cast<Word>(packet.root.data());
    packet.state[0x38 / 4] = reinterpret_cast<Word>(packet.source.data());
    packet.state[0x2c / 4] = reinterpret_cast<Word>(transition_table);
    packet.root[0x5c / 4] = reinterpret_cast<Word>(&scene);
    packet.root[0x64 / 4] = reinterpret_cast<Word>(&physics);
    packet.root[0x34 / 4] = reinterpret_cast<Word>(&owner);
    auto& fast_global = *reinterpret_cast<Word*>(behavior + 0x590fc);
    auto& scratch = *reinterpret_cast<Word*>(ngi + 0x3722c);
    auto& error = *reinterpret_cast<Word*>(behavior + 0x67194);
    const Word saved_fast = fast_global, saved_scratch = scratch, saved_error = error;
    fast_global = reinterpret_cast<Word>(fast); scratch = packet.cell; error = packet.errno_word;
    Image before{}, after{};
    before.control = 0x007f; before.status = packet.stack.status; before.tags = packet.stack.tags;
    before.st = packet.stack.st;
    alignas(16) BYTE saved_host[512];
    const Word mxcsr = packet.mxcsr;
    __asm { fxsave saved_host }
    _mm_setcsr(mxcsr);
    __asm { frstor before }
    using Entry = void (__thiscall*)(Word*, Word);
    reinterpret_cast<Entry>(behavior + 0x1fc00)(packet.state.data(), packet.argument);
    const Word final_mxcsr = _mm_getcsr();
    __asm { fnsave after }
    __asm { fxrstor saved_host }
    packet.stack.status = after.status & 0xffff; packet.stack.tags = after.tags & 0xffff; packet.stack.st = after.st;
    packet.mxcsr = final_mxcsr; packet.cell = scratch; packet.errno_word = error;
    fast_global = saved_fast; scratch = saved_scratch; error = saved_error;
    packet.state[0x24 / 4] = saved_root; packet.state[0x38 / 4] = saved_source;
    packet.state[0x2c / 4] = saved_transition;
    packet.root[0x5c / 4] = saved_scene; packet.root[0x64 / 4] = saved_physics;
    packet.root[0x34 / 4] = saved_owner;
    active = nullptr;
    return valid;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto behavior = map_gog_image(argv[1], 446464, {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99});
    const auto ngi = map_gog_image(argv[2], 253952, {
        0xba,0xb9,0x84,0x0d,0x94,0xf4,0xe4,0xe7,0x4f,0xfc,0x26,0x67,0x77,0x24,0xfa,0x89,
        0x6c,0xf4,0x82,0x38,0x45,0x50,0x4d,0x09,0xa9,0xe0,0x25,0xf8,0x00,0x16,0xed,0xf5});
    if (!behavior || !ngi) return 3;
    // The image's imported FastProc pointer is in its read-only section.
    auto* fast_global = reinterpret_cast<BYTE*>(behavior) + 0x590fc;
    DWORD old_protection;
    if (!VirtualProtect(fast_global, sizeof(Word), PAGE_READWRITE, &old_protection)) return 7;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(packet) || !run(reinterpret_cast<BYTE*>(behavior), reinterpret_cast<BYTE*>(ngi), packet)) return 4;
        if (std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 5;
    }
    DWORD unused;
    VirtualProtect(fast_global, sizeof(Word), old_protection, &unused);
    FreeLibrary(ngi); FreeLibrary(behavior);
    return std::fflush(stdout) == 0 ? 0 : 6;
}
