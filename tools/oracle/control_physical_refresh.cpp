// SHA-checked x86 fixture for Control.dll +0x12ce0. Nested owner calls and
// allocation are intercepted in this process. All backing stores are local.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Record = std::array<Word, 18>;
using Row = std::array<Word, 11>;
using Event = std::array<Word, 10>;
struct Stack { Word status, tags; std::array<std::array<BYTE, 10>, 8> st; };
struct Image { Word control, status, tags, pointers[4]; std::array<std::array<BYTE, 10>, 8> st; };
struct Packet {
    Word mode, scene_id, list_count;
    std::array<Word, 0x5c4 / 4> owner;
    std::array<Record, 8> records, spare;
    std::array<Row, 8> rows;
    std::array<Word, 8> kinds, list;
    std::array<std::array<Word, 2>, 8> objects;
    Stack stack;
    Word event_count;
    std::array<Event, 128> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108);
static_assert(sizeof(Packet) == (3 + 0x5c4 / 4 + 8 * 18 * 2 + 8 * 11 + 8 * 2 + 8 * 2 + 22 + 1 + 128 * 10) * 4);
static constexpr Word RECORD = 0x20000000, SPARE = 0x21000000, ROW = 0x30000000,
    KIND = 0x40000000, OBJECT = 0x50000000, SCENE = 0x60000000,
    QUEUE = 0x61000000, TERRAIN = 0x62000000, LIST = 0x70000000;
struct Object { void** table; Word id, index; };
static Packet* active;
static Object scene, queue, terrain, objects[8];
static Word* list_ptrs[8];
static bool valid;

static Word record_id(Word* p) {
    const auto address = reinterpret_cast<Word>(p);
    const auto a = reinterpret_cast<Word>(active->records.data());
    const auto b = reinterpret_cast<Word>(active->spare.data());
    if (address >= a && address < a + sizeof(active->records)) return RECORD + address - a;
    if (address >= b && address < b + sizeof(active->spare)) return SPARE + address - b;
    valid = false; return 0;
}
static Word object_id(Object* p) {
    if (p == &scene) return SCENE;
    if (p == &queue) return QUEUE;
    if (p == &terrain) return TERRAIN;
    for (Word i = 0; i < 8; ++i) if (p == &objects[i]) return OBJECT + i * 0x100;
    valid = false; return 0;
}
static void event(Word kind, Word a = 0, Word b = 0, Word c = 0, Word d = 0,
                  Word e = 0, Word f = 0, Word g = 0) {
    if (active->event_count >= active->events.size()) { valid = false; return; }
    active->events[active->event_count++] = {kind, a, b, c, d, e, f, g,
        active->owner[0x580 / 4], active->owner[0x560 / 4]};
}
static Word __stdcall collect(Object* self, Word* sphere, Word* mask, Word*** output) {
    if (self != &terrain) valid = false;
    event(0x0c, sphere[0], sphere[1], sphere[2], sphere[3], *mask);
    *output = list_ptrs;
    return active->list_count;
}
static Object* __stdcall find(Object* self, Word key) {
    if (self != &queue) valid = false;
    event(0x2c, key);
    return key < 8 ? &objects[key] : nullptr;
}
static Word __fastcall identity(Object* self, void*) {
    event(0x24, object_id(self), self->id);
    return self->id;
}
static Word __fastcall query(Object* self, Word selector, Object** output) {
    if (selector != 0x16 || !output) { valid = false; return 0; }
    const Word success = active->objects[self->index][1] != 0;
    event(0, object_id(self), selector, success);
    if (success) *output = self;
    return success;
}
static void __stdcall apply(Object* self, Word* record) { event(0x20, object_id(self), record_id(record)); }
static void __fastcall update(Word* owner, void*, Word ordinal, Word* record) {
    if (owner != active->owner.data()) valid = false;
    event(0x64, ordinal, record_id(record));
}
static void __fastcall delta(Word* owner, void*, Word ordinal, Word amount, Word accumulate) {
    if (owner != active->owner.data() || accumulate != 0) valid = false;
    event(0x10f30, ordinal, amount, accumulate);
}
static void __fastcall apply_record(Word* owner, void*, Word ordinal, Word* record) {
    if (owner != active->owner.data()) valid = false;
    event(0x10030, ordinal, record_id(record));
    if ((active->mode & 0x100) && active->owner[0x560 / 4]) active->rows[0][10] ^= 0x10;
}
static void __fastcall cascade(Word* owner, void*, Word ordinal, Word effects) {
    if (owner != active->owner.data() || ordinal != 0 || effects != 1) valid = false;
    event(0x11130, ordinal, effects);
}
static Word* __cdecl allocate(Word bytes) {
    event(0x32ded, bytes);
    if (active->mode & 0x200) return nullptr;
    if (bytes > sizeof(active->spare)) { valid = false; return nullptr; }
    return active->spare[0].data();
}
static void __cdecl release(Word* p) { event(0x32de2, record_id(p)); }
static bool patch_call(BYTE* image, Word rva, void* destination) {
    auto* site = image + rva;
    if (site[0] != 0xe8) return false;
    const auto displacement = static_cast<Word>(reinterpret_cast<std::uintptr_t>(destination) -
                                                reinterpret_cast<std::uintptr_t>(site + 5));
    std::memcpy(site + 1, &displacement, 4);
    return true;
}
static Word* translate(Word value, Word base, Word* backing, Word bytes) {
    if (value < base || value >= base + bytes || ((value - base) & 3)) { valid = false; return nullptr; }
    return backing + (value - base) / 4;
}
static bool run(BYTE* image, Packet& p) {
    if (p.owner[0x580 / 4] > 8 || p.owner[0x560 / 4] > 8 || p.list_count > 8 ||
        p.owner[0x57c / 4] != RECORD || p.owner[0x55c / 4] != ROW) return false;
    active = &p; valid = true; p.event_count = 0; p.events.fill({});
    void* scene_table[10]{}; scene_table[9] = reinterpret_cast<void*>(identity);
    void* terrain_table[4]{}; terrain_table[3] = reinterpret_cast<void*>(collect);
    void* queue_table[12]{}; queue_table[11] = reinterpret_cast<void*>(find);
    void* object_table[10]{}; object_table[0] = reinterpret_cast<void*>(query);
    object_table[8] = reinterpret_cast<void*>(apply); object_table[9] = reinterpret_cast<void*>(identity);
    void* owner_table[26]{}; owner_table[25] = reinterpret_cast<void*>(update);
    scene = {scene_table, p.scene_id, 0}; queue = {queue_table, 0, 0};
    terrain = {terrain_table, 0, 0};
    for (Word i = 0; i < 8; ++i) {
        objects[i] = {object_table, p.objects[i][0], i};
        if (p.list[i] >= 8) return false;
        list_ptrs[i] = reinterpret_cast<Word*>(&objects[p.list[i]]);
    }
    const Word old_vtable = p.owner[0];
    p.owner[0] = reinterpret_cast<Word>(owner_table);
    p.owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    p.owner[0x40 / 4] = reinterpret_cast<Word>(&queue);
    p.owner[0x44 / 4] = reinterpret_cast<Word>(&terrain);
    p.owner[0x57c / 4] = reinterpret_cast<Word>(p.records.data());
    p.owner[0x55c / 4] = reinterpret_cast<Word>(p.rows.data());
    for (auto* array : {&p.records, &p.spare}) for (auto& r : *array) {
        if (r[0] != 0) {
            Word* k = translate(r[0], KIND, p.kinds.data(), sizeof(p.kinds));
            if (!k) return false;
            r[0] = reinterpret_cast<Word>(k);
        }
    }
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status; before.tags = p.stack.tags; before.st = p.stack.st;
    alignas(16) BYTE saved_host[512];
    __asm { fxsave saved_host }
    __asm { frstor before }
    void* entry = image + 0x12ce0;
    Word* owner = p.owner.data();
    __asm { mov ecx, owner }
    __asm { call dword ptr [entry] }
    __asm { fnsave after }
    __asm { fxrstor saved_host }
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff; p.stack.st = after.st;
    p.owner[0] = old_vtable; p.owner[0x1c / 4] = SCENE;
    p.owner[0x40 / 4] = QUEUE; p.owner[0x44 / 4] = TERRAIN; p.owner[0x55c / 4] = ROW;
    p.owner[0x57c / 4] = record_id(reinterpret_cast<Word*>(p.owner[0x57c / 4]));
    for (auto* array : {&p.records, &p.spare}) for (auto& r : *array) {
        if (r[0]) {
            const auto address = r[0], base = reinterpret_cast<Word>(p.kinds.data());
            if (address < base || address >= base + sizeof(p.kinds) || ((address - base) & 3)) valid = false;
            else r[0] = KIND + address - base;
        }
    }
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
    const std::array<std::pair<Word, void*>, 5> calls = {{{
        0x12ef2, reinterpret_cast<void*>(delta)}, {0x12f4b, reinterpret_cast<void*>(apply_record)},
        {0x1304e, reinterpret_cast<void*>(allocate)}, {0x130e1, reinterpret_cast<void*>(release)},
        {0x13136, reinterpret_cast<void*>(cascade)}}};
    DWORD protection, ignored;
    if (!VirtualProtect(image + 0x12ef2, 0x249, PAGE_EXECUTE_READWRITE, &protection)) return 7;
    bool patched = true;
    for (const auto& call : calls) patched = patch_call(image, call.first, call.second) && patched;
    FlushInstructionCache(GetCurrentProcess(), image + 0x12ef2, 0x249);
    VirtualProtect(image + 0x12ef2, 0x249, protection, &ignored);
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
