// SHA-checked x86 fixture for Control.dll +0xf940, +0xfac0 and +0xfca0.
// Virtual receivers are owned by this process. Pointer identities are restored
// in the packet, and the entire owner, rows, call log and x87 state are returned.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 11>;
using Record = std::array<Word, 7>;
using Extra = std::array<Word, 5>;
using Event = std::array<Word, 10>;
struct Stack { Word status, tags; std::array<std::array<BYTE, 10>, 8> st; };
struct Image { Word control, status, tags, pointers[4]; std::array<std::array<BYTE, 10>, 8> st; };
struct Packet {
    Word mode, range_start, range_count, extra_count;
    std::array<Word, 0x5c4 / 4> owner;
    std::array<Row, 4> rows;
    std::array<std::array<Word, 3>, 4> sources;
    std::array<Word, 27> profile;
    std::array<Word, 4> adjustment;
    std::array<Record, 4> records;
    std::array<Extra, 4> extras;
    Stack stack;
    Word event_count;
    std::array<Event, 64> events;
};
static_assert(sizeof(Stack) == 88 && sizeof(Image) == 108);
static_assert(sizeof(Packet) == (4 + 0x5c4 / 4 + 4 * 11 + 4 * 3 + 27 + 4 + 4 * 7 + 4 * 5 + 22 + 1 + 64 * 10) * 4);
static constexpr Word OWNER = 0x10000000, PROVIDER = 0x20000000, AUX = 0x21000000,
    PROFILE = 0x22000000, ROWS = 0x23000000, ADJUST = 0x24000000, SOURCE = 0x25000000,
    VALUE = 0x26000000;
struct Object { const void** vtable; };
static Packet* active;
static Object provider, aux;
static Word cursor, current;
static bool valid;

static void event(Word receiver, Word slot, std::initializer_list<Word> args,
                  std::initializer_list<Word> output, Word eax) {
    if (active->event_count >= active->events.size() || args.size() > 3 || output.size() > 2) {
        valid = false; return;
    }
    auto& e = active->events[active->event_count++];
    e[0] = receiver; e[1] = slot; e[2] = static_cast<Word>(args.size());
    unsigned i = 3; for (const auto value : args) e[i++] = value;
    e[6] = static_cast<Word>(output.size());
    i = 7; for (const auto value : output) e[i++] = value;
    e[9] = eax;
}
static Word value_id(Word index, Word field) { return VALUE + index * 0x100 + field * 4; }
static void __stdcall provider_pointer(Object* self, Word index, Word selector, Word** output) {
    if (self != &provider) { valid = false; return; }
    Word field = 0;
    if (selector == 0xd) {
        current = cursor++; field = 0;
        if (index != current) { std::fprintf(stderr, "pointer d index=%u current=%u\n", index, current); valid = false; }
        if (current == 0) {
            if (active->mode & 0x100) active->owner[0x560 / 4] = active->records[0][6];
            if (active->mode & 0x200) active->owner[0x55c / 4] = reinterpret_cast<Word>(active->rows.data() + 1);
            if (active->mode & 0x400) { __asm { fld1 } }
        }
    }
    else if (selector == 0xe) {
        field = 1;
        if (index != current) { std::fprintf(stderr, "pointer e index=%u current=%u\n", index, current); valid = false; }
    }
    else if (selector == 0x10) field = 2;
    else if (selector == 0xf) field = 3;
    else { valid = false; return; }
    const Word actual = selector == 0xd || selector == 0xe ? current : index;
    if (actual >= 4) { valid = false; return; }
    *output = &active->records[actual][field];
    event(PROVIDER, 0xc, {index, selector}, {value_id(actual, field)}, 0);
}
static Word __stdcall provider_status(Object* self, Word zero) {
    if (self != &provider || current >= 4) { valid = false; return 0; }
    const Word result = active->records[current][4];
    event(PROVIDER, 0x48, {zero}, {}, result); return result;
}
static void __stdcall provider_set(Object* self, Word zero, Word selector, Word value) {
    if (self != &provider) valid = false;
    event(PROVIDER, 0x34, {zero, selector, value}, {}, 0);
}
static Word __stdcall provider_start(Object* self, Word zero) {
    if (self != &provider) valid = false;
    event(PROVIDER, 0x38, {zero}, {}, active->range_start); return active->range_start;
}
static Word __stdcall provider_count(Object* self, Word zero) {
    if (self != &provider) valid = false;
    event(PROVIDER, 0x3c, {zero}, {}, active->range_count); return active->range_count;
}
static void __fastcall embedded(Word* self, Word zero, Word selector, Word* output) {
    if (self != active->owner.data() + 1 || current >= 4) { valid = false; return; }
    output[0] = active->records[current][5];
    event(OWNER + 4, 0xc, {zero, selector}, {output[0]}, 0);
}
static Word __fastcall aux_count(Object* self) {
    if (self != &aux) valid = false;
    event(AUX, 0xc, {}, {}, active->extra_count); return active->extra_count;
}
static Word __fastcall aux_kind(Object* self, Word index) {
    if (self != &aux || index >= 4) { valid = false; return 0; }
    const Word result = active->extras[index][0];
    event(AUX, 0x20, {index}, {}, result); return result;
}
static Word __fastcall aux_value(Object* self, Word index, Word selector, Word* output) {
    if (self != &aux || index >= 4) { valid = false; return 0; }
    const auto& e = active->extras[index];
    Word bit = 0, value = 0;
    if (selector == 0x200) { bit = 1; value = e[1]; }
    else if (selector == 0x100) { bit = 2; value = e[2]; }
    else if (selector == 0xe00) { bit = 4; value = e[3]; }
    else valid = false;
    const Word result = (e[4] & bit) != 0;
    if (result) { *output = value; event(AUX, 0x18, {index, selector}, {value}, result); }
    else event(AUX, 0x18, {index, selector}, {}, result);
    return result;
}
static bool run(BYTE* image, Packet& p) {
    const Word mode = p.mode & 3;
    if ((p.mode & ~0x703u) || p.owner[0x560 / 4] > 4 || p.extra_count > 4 ||
        ((mode == 0 || mode == 3) && p.owner[0x560 / 4] && p.owner[0x20 / 4] != PROVIDER) ||
        p.owner[0x46c / 4] != PROFILE || p.owner[0x55c / 4] != ROWS) return false;
    active = &p; cursor = current = 0; valid = true;
    p.event_count = 0; p.events.fill({});
    const Word embedded_table_saved = p.owner[4 / 4], provider_saved = p.owner[0x20 / 4],
        aux_saved = p.owner[0x38 / 4], profile_saved = p.owner[0x46c / 4],
        rows_saved = p.owner[0x55c / 4], adjustment_saved = p.owner[0x5b4 / 4];
    std::array<Word, 4> source_saved{};
    const void* provider_table[19]{}, *aux_table[9]{}, *embedded_table[4]{};
    provider_table[3] = reinterpret_cast<void*>(provider_pointer);
    provider_table[13] = reinterpret_cast<void*>(provider_set);
    provider_table[14] = reinterpret_cast<void*>(provider_start);
    provider_table[15] = reinterpret_cast<void*>(provider_count);
    provider_table[18] = reinterpret_cast<void*>(provider_status);
    aux_table[3] = reinterpret_cast<void*>(aux_count);
    aux_table[6] = reinterpret_cast<void*>(aux_value);
    aux_table[8] = reinterpret_cast<void*>(aux_kind);
    embedded_table[3] = reinterpret_cast<void*>(embedded);
    provider = {provider_table}; aux = {aux_table};
    p.owner[1] = reinterpret_cast<Word>(embedded_table);
    if (provider_saved) p.owner[0x20 / 4] = reinterpret_cast<Word>(&provider);
    if (aux_saved) p.owner[0x38 / 4] = reinterpret_cast<Word>(&aux);
    p.owner[0x46c / 4] = reinterpret_cast<Word>(p.profile.data());
    p.owner[0x55c / 4] = reinterpret_cast<Word>(p.rows.data());
    if (adjustment_saved) p.owner[0x5b4 / 4] = reinterpret_cast<Word>(p.adjustment.data());
    for (unsigned i = 0; i < 4; ++i) {
        source_saved[i] = p.rows[i][0];
        if (source_saved[i] != SOURCE + i * 0x100) return false;
        p.rows[i][0] = reinterpret_cast<Word>(p.sources[i].data());
    }
    Image before{}, after{};
    before.control = 0x007f; before.status = p.stack.status; before.tags = p.stack.tags; before.st = p.stack.st;
    alignas(16) BYTE saved_host[512];
    __asm { fxsave saved_host }
    __asm { frstor before }
    using Entry = void (__fastcall*)(Word*);
    auto call = [&](Word rva) { reinterpret_cast<Entry>(image + rva)(p.owner.data()); };
    if (mode == 0 || mode == 3) call(0xf940);
    if (mode == 1 || mode == 3) call(0xfac0);
    if (mode == 2 || mode == 3) call(0xfca0);
    __asm { fnsave after }
    __asm { fxrstor saved_host }
    p.stack.status = after.status & 0xffff; p.stack.tags = after.tags & 0xffff; p.stack.st = after.st;
    p.owner[1] = embedded_table_saved; p.owner[0x20 / 4] = provider_saved; p.owner[0x38 / 4] = aux_saved;
    p.owner[0x46c / 4] = profile_saved; p.owner[0x5b4 / 4] = adjustment_saved;
    if (p.owner[0x55c / 4] == reinterpret_cast<Word>(p.rows.data())) p.owner[0x55c / 4] = rows_saved;
    else if (p.owner[0x55c / 4] == reinterpret_cast<Word>(p.rows.data() + 1)) p.owner[0x55c / 4] = ROWS + 0x2c;
    else valid = false;
    for (unsigned i = 0; i < 4; ++i) p.rows[i][0] = source_saved[i];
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
    // DONT_RESOLVE_DLL_REFERENCES skips the initializer at +0x63c5.
    auto* image = reinterpret_cast<BYTE*>(module);
    *reinterpret_cast<Word*>(image + 0x424a8) = 0x3e4ccccd;
    *reinterpret_cast<Word*>(image + 0x424ac) = 0x3e99999a;
    Packet packet{};
    for (;;) {
        const auto n = std::fread(&packet, 1, sizeof(packet), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(packet)) { std::fprintf(stderr, "short packet %zu\n", n); return 4; }
        if (!run(image, packet)) {
            std::fprintf(stderr, "invalid mode=%u rows=%u provider=%08x aux=%08x events=%u cursor=%u\n",
                packet.mode, packet.owner[0x560 / 4], packet.owner[0x20 / 4], packet.owner[0x38 / 4], packet.event_count, cursor);
            return 4;
        }
        if (std::fwrite(&packet, 1, sizeof(packet), stdout) != sizeof(packet)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
