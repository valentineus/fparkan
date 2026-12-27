// SHA-checked x86 Control.dll +0x10030. Virtual calls and +0x10f30 are
// observed at their boundaries, with mutable local backing storage.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 11>;
using Event = std::array<Word, 10>;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct Stack { Word status, tags; Registers registers; };
struct Image { Word control, status, tags, pointers[4]; Registers registers; };
struct Packet {
    Word ordinal, behavior, scene_ids[2], post_kind, replacement[5];
    std::array<Word, 0x5c4 / 4> owner;
    std::array<std::array<Row, 3>, 2> rows;
    std::array<Word, 18> record;
    std::array<Word, 2> kinds;
    std::array<std::array<Word, 3>, 2> coefficients;
    std::array<Word, 4> sphere;
    Stack stack;
    Word event_count;
    std::array<Event, 8> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108);
static_assert(sizeof(Packet) == (10 + 0x5c4 / 4 + 2 * 3 * 11 + 18 + 2 +
                                 2 * 3 + 4 + 22 + 1 + 8 * 10) * 4);
static constexpr Word ROW_A = 0x20000000, ROW_B = 0x21000000, RECORD = 0x30000000,
    KIND = 0x40000000, COEFFICIENT = 0x50000000, SCENE = 0x60000000, QUERY = 0x61000000;
struct Object { void** table; };
static Packet* active;
static Object scene, query;
static BYTE* image;
static Word identity_count;
static bool valid;

static void event(Event value) {
    if (active->event_count >= active->events.size()) { valid = false; return; }
    active->events[active->event_count++] = value;
}

static void touch_stack() {
    __asm { fld1 }
    __asm { fstp st(0) }
}

static Word __fastcall identity(Object* self, void*) {
    if (self != &scene || identity_count >= 2) { valid = false; return 0; }
    const Word id = active->scene_ids[identity_count++];
    event({0x24, SCENE, id, identity_count, 0, 0, 0, 0, 0, 0});
    if (identity_count == 1) {
        if (active->behavior & 1) active->owner[0x55c / 4] = reinterpret_cast<Word>(active->rows[1].data());
        if (active->behavior & 2) active->record[0] = reinterpret_cast<Word>(&active->kinds[1]);
    }
    if (identity_count == 2 && (active->behavior & 4)) touch_stack();
    return id;
}

static void __fastcall sphere_query(Object* self, Word* pair, Word selector, Word* sphere, const void* filter) {
    if (self != &query || !pair || selector != 2 || !sphere ||
        filter != image + 0x436e0) { valid = false; return; }
    event({0x0c, QUERY, pair[0], pair[1], selector, 0x436e0,
           sphere[0], sphere[1], sphere[2], sphere[3]});
    std::memcpy(sphere, active->sphere.data(), 4 * sizeof(Word));
    if (active->behavior & 8) active->record[0] = reinterpret_cast<Word>(&active->kinds[1]);
    if (active->behavior & 16) {
        active->record[13] = active->replacement[0];
        for (Word i = 0; i < 3; ++i) active->record[7 + i] = active->replacement[1 + i];
        active->record[14] = active->replacement[4];
    }
    if (active->behavior & 32) active->owner[0x5b4 / 4] = reinterpret_cast<Word>(active->coefficients[1].data());
    if (active->behavior & 64) touch_stack();
}

static void __fastcall apply_delta(Word* owner, void*, Word ordinal, Word delta, Word accumulate) {
    if (owner != active->owner.data() || accumulate != 1) { valid = false; return; }
    event({0x10f30, ordinal, delta, accumulate, 0, 0, 0, 0, 0, 0});
    if (active->behavior & 128) owner[0x598 / 4] ^= 1;
}

static bool patch_call() {
    BYTE* site = image + 0x1028c;
    std::int32_t old;
    std::memcpy(&old, site + 1, 4);
    if (*site != 0xe8 || site + 5 + old != image + 0x10f30) return false;
    const Word displacement = reinterpret_cast<Word>(&apply_delta) - reinterpret_cast<Word>(site + 5);
    DWORD protection, ignored;
    if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    std::memcpy(site + 1, &displacement, 4);
    FlushInstructionCache(GetCurrentProcess(), site, 5);
    VirtualProtect(site, 5, protection, &ignored);
    return true;
}

static bool run(Packet& p) {
    if (p.ordinal >= 3 || (p.owner[0x55c / 4] != ROW_A && p.owner[0x55c / 4] != ROW_B) ||
        (p.owner[0x5b4 / 4] != 0 && p.owner[0x5b4 / 4] != COEFFICIENT &&
         p.owner[0x5b4 / 4] != COEFFICIENT + 0x100) ||
        (p.record[0] != KIND && p.record[0] != KIND + 4)) return false;
    for (const auto& bank : p.rows) for (const auto& row : bank)
        if (row[1] != 0xffffffff && row[1] >= 3) return false;
    active = &p; identity_count = 0; valid = true; p.event_count = 0; p.events.fill({});
    void* scene_table[10]{}; scene_table[9] = reinterpret_cast<void*>(&identity);
    void* query_table[4]{}; query_table[3] = reinterpret_cast<void*>(&sphere_query);
    scene.table = scene_table; query.table = query_table;
    const Word old_rows = p.owner[0x55c / 4], old_coeff = p.owner[0x5b4 / 4];
    const Word old_kind = p.record[0], old_scene = p.owner[0x1c / 4], old_query = p.owner[0x28 / 4];
    p.owner[0x55c / 4] = reinterpret_cast<Word>(p.rows[old_rows == ROW_A ? 0 : 1].data());
    if (old_coeff) p.owner[0x5b4 / 4] = reinterpret_cast<Word>(p.coefficients[old_coeff == COEFFICIENT ? 0 : 1].data());
    p.record[0] = reinterpret_cast<Word>(&p.kinds[old_kind == KIND ? 0 : 1]);
    p.owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    p.owner[0x28 / 4] = reinterpret_cast<Word>(&query);
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status;
    before.tags = p.stack.tags; before.registers = p.stack.registers;
    alignas(16) BYTE saved[512];
    void* entry = image + 0x10030;
    Word* owner = p.owner.data(); Word* record = p.record.data(); const Word ordinal = p.ordinal;
    __asm {
        fxsave saved
        lea eax, before
        frstor [eax]
        push record
        push ordinal
        mov ecx, owner
        call entry
        lea eax, after
        fnsave [eax]
        fxrstor saved
    }
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff;
    p.stack.registers = after.registers;
    const Word row_ptr = p.owner[0x55c / 4], coeff_ptr = p.owner[0x5b4 / 4], kind_ptr = p.record[0];
    if (row_ptr == reinterpret_cast<Word>(p.rows[0].data())) p.owner[0x55c / 4] = ROW_A;
    else if (row_ptr == reinterpret_cast<Word>(p.rows[1].data())) p.owner[0x55c / 4] = ROW_B;
    else valid = false;
    if (!coeff_ptr) p.owner[0x5b4 / 4] = 0;
    else if (coeff_ptr == reinterpret_cast<Word>(p.coefficients[0].data())) p.owner[0x5b4 / 4] = COEFFICIENT;
    else if (coeff_ptr == reinterpret_cast<Word>(p.coefficients[1].data())) p.owner[0x5b4 / 4] = COEFFICIENT + 0x100;
    else valid = false;
    if (kind_ptr == reinterpret_cast<Word>(&p.kinds[0])) p.record[0] = KIND;
    else if (kind_ptr == reinterpret_cast<Word>(&p.kinds[1])) p.record[0] = KIND + 4;
    else valid = false;
    p.owner[0x1c / 4] = old_scene; p.owner[0x28 / 4] = old_query;
    active = nullptr;
    return valid;
}

int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    if (!patch_call()) return 7;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(packet) || !run(packet) ||
            std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 4;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 5 : 0;
}
