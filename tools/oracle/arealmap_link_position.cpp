// Controlled x86 calls to the original system-position and class-3 link paths.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <float.h>
#include <intrin.h>
#include <io.h>
#include <fcntl.h>

using Word = std::uint32_t;
using Pair = std::array<Word, 2>;
using Request = std::array<Word, 56>;
constexpr unsigned MaxEvents = 640, ReplyWords = 90 + MaxEvents * 5 + 257;
using Reply = std::array<Word, ReplyWords>;
static const BYTE* image;
static Request input;
static std::array<std::array<Word, 5>, MaxEvents> events;
static Word event_count;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool value, unsigned line) {
    if (value) return;
    std::fprintf(stderr, "check at %u\n", line);
    std::abort();
}
#define CHECK(value) check((value), __LINE__)
static void event(Word kind, Word site, Word a = 0, Word b = 0, Word c = 0) {
    CHECK(event_count < MaxEvents);
    events[event_count++] = {kind, site, a, b, c};
}

// The logger is an external boundary. Each original call site is patched to
// record its arguments and return the same stream pointer.
template<Word Rva> __declspec(noinline) static Word __fastcall log_call(Word receiver, Word, Word arg) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    if constexpr (Rva == 0x2ced0) arg = arg - ptr(image) + 0x10000000;
    const Word normalized = receiver == ptr(image) + 0x43420 ? 0x10043420 : receiver;
    event(8, site, Rva, normalized, arg);
    return receiver;
}

struct Object { Word* table; Word index; std::array<Word, 3> items; };
static std::array<Object, 4> objects;
static std::array<Word, 13> object_table;
static std::array<Word, 14> queue_table;
static Word queue;
static std::array<Word, 4> object_list;
static Word field(Word index, Word field_index) { return input[8 + index * 12 + field_index]; }
static Word __cdecl get_queue() { event(1, input[0] == 3 ? 0x23c80 : 0x2354e); return ptr(&queue); }
static Word* __stdcall classes(Word* self, Word kind, Word* count) {
    CHECK(self == &queue && kind == 3);
    *count = input[0] == 2 ? 0 : input[7];
    event(2, input[0] == 3 ? 0x23c8f : 0x2355d, kind, *count);
    return object_list.data();
}
static Word __fastcall query(Object* self, Word iid, Word* out) {
    const Word mask = iid == 0x303 ? 2 : 4;
    const Word success = (field(self->index, 0) & mask) != 0;
    CHECK(iid == 0x303 || iid == 0x10);
    const Word site = input[0] == 3 ? (iid == 0x303 ? 0x23cc5 : 0x23cdd)
                                   : (iid == 0x303 ? 0x23594 : 0x235ad);
    event(3, site, self->index, iid, success);
    *out = success ? ptr(self) : 0;
    return success;
}
static Word __stdcall object_id(Object* self) {
    const Word id = field(self->index, 1);
    event(4, input[0] == 3 ? 0x23cee : 0x235be, self->index, id);
    return id;
}
static Word __stdcall item_count(Object* self) {
    const Word count = field(self->index, 2);
    event(5, input[0] == 3 ? 0x23d03 : 0x235d3, self->index, count);
    return count;
}
static Word __stdcall item_at(Object* self, Word index) {
    CHECK(index < self->items.size());
    event(6, input[0] == 3 ? 0x23d1c : 0x235ec, self->index, index);
    return ptr(&self->items[index]);
}
static Word __stdcall position(Object* self, Word item, Word* out) {
    CHECK(item < self->items.size());
    event(7, input[0] == 3 ? 0x23d2f : 0x235ff, self->index, item);
    out[0] = field(self->index, 3 + item * 3); out[1] = field(self->index, 4 + item * 3);
    out[2] = 0; out[3] = field(self->index, 5 + item * 3);
    return 0;
}

struct Patch { Word site; std::array<BYTE, 5> saved; };
static Patch patch(Word site, Word target, Word replacement) {
    BYTE* p = const_cast<BYTE*>(image) + site;
    Patch saved{site, {}};
    std::memcpy(saved.saved.data(), p, 5);
    Word rel;
    std::memcpy(&rel, p + 1, 4);
    CHECK(p[0] == 0xe8 && ptr(p + 5) + rel == ptr(image) + target);
    DWORD protection, ignored;
    CHECK(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection));
    rel = replacement - ptr(p + 5);
    std::memcpy(p + 1, &rel, 4);
    CHECK(VirtualProtect(p, 5, protection, &ignored));
    CHECK(FlushInstructionCache(GetCurrentProcess(), p, 5));
    return saved;
}
static void restore(const Patch& saved) {
    BYTE* p = const_cast<BYTE*>(image) + saved.site;
    DWORD protection, ignored;
    CHECK(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection));
    std::memcpy(p, saved.saved.data(), 5);
    CHECK(VirtualProtect(p, 5, protection, &ignored));
    CHECK(FlushInstructionCache(GetCurrentProcess(), p, 5));
}

static Word bits(float f) { Word n; std::memcpy(&n, &f, 4); return n; }
using LinkPolygon = std::array<Word, 12>;
static LinkPolygon rectangle(float x0, float y0, float x1, float y1) {
    return {bits(x0),bits(y0),0, bits(x1),bits(y0),0,
            bits(x1),bits(y1),0, bits(x0),bits(y1),0};
}

// Primary links to a neighbor with zero, one, or multiple nested targets.
static void run_neighbor(Reply& reply) {
    using Construct = Word (__fastcall*)(Word*);
    using Link = Word (__thiscall*)(Word*, Word);
    using Clear = Word (__thiscall*)(Word*, Word);
    auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x29900);
    auto link = reinterpret_cast<Link>(const_cast<BYTE*>(image) + 0x23240);
    std::array<Word, 0x40 / 4> system{};
    std::array<Word, 2 * 0x78 / 4> rows{};
    std::array<std::array<Word, 9>, 2> raw{};
    std::array<Word, 4> edges{1,0,1,1};
    std::array<Word, 0x80 / 4> aux{};
    std::array<Word, 2 * 0xa0 / 4> children{};
    std::array<Word, 2 * 0x14 / 4> groups{};
    std::array<Word, 2> choices{};
    CHECK(input[15] <= 2 && input[4] < 2 && input[5] < 2);
    system[0x30 / 4] = ptr(rows.data());
    for (Word i = 0; i < 2; ++i) {
        Word* row = rows.data() + i * 0x78 / 4;
        CHECK(construct(row) == ptr(row));
        row[1] = ptr(raw[i].data());
        raw[i][0] = input[6 + i * 2];
        raw[i][1] = input[7 + i * 2];
        raw[i][2] = input[20 + i];
        raw[i][8] = i == 0 ? 1 : input[14];
        children[i * 0xa0 / 4 + 1] = input[10 + i * 2];
        children[i * 0xa0 / 4 + 2] = input[11 + i * 2];
        children[i * 0xa0 / 4 + 3] = input[22 + i];
        groups[i * 0x14 / 4 + 1] = input[2 + i];
        groups[i * 0x14 / 4 + 3] = ptr(&choices[i]);
        choices[i] = input[4 + i];
    }
    rows[2] = input[15];
    rows[4] = ptr(edges.data());
    if (input[1]) {
        rows[0x78 / 4 + 0x4c / 4] = ptr(aux.data());
        aux[0x3c / 4] = ptr(children.data());
        aux[0x78 / 4] = ptr(groups.data());
    }
    auto* round = reinterpret_cast<Word*>(ptr(image) + 0x3d0c0);
    round[0] = 0x11223344; round[1] = 0x55667788;
    event_count = 0;
    const WORD cw = 0x007f;
    const Word seed = 0x3fc00000;
    struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; } fpu{};
    __asm { fninit }
    __asm { fldcw cw }
    __asm { fld dword ptr [seed] }
    const Word result = link(system.data(), 0);
    CHECK(result == rows[0x44 / 4]);
    reply[2] = result != 0;
    const Word offsets[] = {0x28,0x2c,0x30,0x34,0x38,0x3c,0x40,0x44,0x54,0x58,0x5c};
    for (Word i = 0; i < 11; ++i) {
        const Word value = rows[offsets[i] / 4];
        reply[11+i] = (offsets[i] == 0x44 || offsets[i] == 0x5c) ? Word(value != 0) : value;
    }
    const Word length = rows[0x54 / 4];
    CHECK(length <= 2);
    if (length) std::memcpy(reply.data()+22, reinterpret_cast<const void*>(rows[0x5c / 4]), length*16);
    __asm { fnsave fpu }
    reply[3] = round[0]; reply[4] = round[1];
    reply[5] = fpu.status & 0xffff; reply[6] = fpu.tags & 0xffff;
    std::memcpy(reply.data()+7, fpu.st[0], 10);
    reply[10] = event_count;
    for (Word i = 0; i < event_count; ++i)
        std::copy(events[i].begin(), events[i].end(), reply.begin()+90+i*5);
    auto clear = reinterpret_cast<Clear>(const_cast<BYTE*>(image) + 0x4280);
    clear(rows.data()+0x50/4, 0);
}
#include "arealmap_link_nested.h"

static void run(Reply& reply) {
    using Construct = Word (__fastcall*)(Word*);
    using Reference = Word (__stdcall*)(Word*, Word*, const Word*);
    using Link = Word (__thiscall*)(Word*, Word);
    using Clear = Word (__thiscall*)(Word*, Word);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x29900);
    const auto reference = reinterpret_cast<Reference>(const_cast<BYTE*>(image) + 0x24110);
    const auto link = reinterpret_cast<Link>(const_cast<BYTE*>(image) + 0x23240);
    std::array<Word, 0x1cc / 4> system{};
    std::array<Word, 3 * 0x78 / 4> rows{};
    std::array<std::array<Word, 9>, 3> raw{};
    std::array<std::array<Word, 8>, 3> links{};
    std::array<std::array<Word, 0x68 / 4>, 3> owners{};
    std::array<std::array<Word, 2 * 0xa0 / 4>, 3> first{};
    std::array<std::array<Word, 2 * 0x14 / 4>, 3> overlap{};
    std::array<std::array<Word, 2 * 0x14 / 4>, 3> second{};
    const std::array<LinkPolygon, 3> polygons = {
        rectangle(1,1,9,9), rectangle(7,1,15,9), rectangle(1,10,19,19)};
    const std::array<LinkPolygon, 6> nested = {
        rectangle(2,2,4,4), rectangle(4,4,6,6), rectangle(3,3,5,5), rectangle(6,6,8,8),
        rectangle(3,3,4,4), rectangle(5,5,6,6)};
    std::array<std::uint16_t, 3> candidates{};
    for (Word i = 0; i < 3; ++i) candidates[i] = static_cast<std::uint16_t>((input[4] >> (2*i)) & 3);
    Word descriptor = input[3] << 22;
    CHECK(input[3] <= 3 && input[6] < 3 && input[7] <= 4);
    system[0] = ptr(image) + 0x39810;
    system[0x28/4] = 3; system[0x30/4] = ptr(rows.data());
    system[0x198/4] = system[0x19c/4] = 0;
    system[0x1a4/4] = system[0x1a8/4] = bits(20);
    system[0x1b0/4] = system[0x1b4/4] = bits(0.05f);
    system[0x1bc/4] = system[0x1c0/4] = 1;
    system[0x1c4/4] = ptr(&descriptor); system[0x1c8/4] = ptr(candidates.data());
    for (Word i = 0; i < 3; ++i) {
        Word* row = rows.data() + i * 0x78 / 4;
        CHECK(construct(row) == ptr(row));
        row[1] = ptr(raw[i].data()); row[2] = 4; row[3] = ptr(polygons[i].data());
        links[i].fill(UINT32_MAX); row[4] = ptr(links[i].data()); raw[i][8] = 1;
        if (input[5] & (1u << i)) {
            row[0x4c/4] = ptr(owners[i].data());
            auto& owner = owners[i];
            owner[0x34/4] = 2; owner[0x3c/4] = ptr(first[i].data());
            owner[0x48/4] = (input[5] & (8u << i)) ? 2 : 0;
            owner[0x50/4] = ptr(overlap[i].data());
            owner[0x5c/4] = 2; owner[0x64/4] = ptr(second[i].data());
            for (Word j = 0; j < 2; ++j) {
                first[i][(j*0xa0+0x10)/4] = 4;
                first[i][(j*0xa0+0x14)/4] = ptr(nested[j].data());
                overlap[i][(j*0x14+4)/4] = 4;
                overlap[i][(j*0x14+0xc)/4] = ptr(nested[j+4].data());
                second[i][(j*0x14+4)/4] = 4;
                second[i][(j*0x14+0xc)/4] = ptr(nested[j+2].data());
            }
        }
    }
    for (Word i = 0; i < 4; ++i) {
        objects[i] = {object_table.data(), i, {0,1,2}};
        object_list[i] = (field(i,0) & 1) ? ptr(&objects[i]) : 0;
    }
    const Word round_slot = ptr(image) + 0x3d0c0;
    auto* round = reinterpret_cast<Word*>(round_slot);
    round[0] = 0x11223344; round[1] = 0x55667788;
    event_count = 0;
    const WORD cw = 0x007f;
    const Word seed = 0x3fc00000;
    struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; } fpu{};
    static_assert(sizeof(FpuImage) == 108);
    __asm { fninit }
    __asm { fldcw cw }
    __asm { fld dword ptr [seed] }
    if (input[0] == 0) {
        const Word point[2] = {input[1], input[2]};
        Word out[2]{};
        CHECK(reference(system.data(), out, point) == ptr(out));
        reply[0] = out[0]; reply[1] = out[1];
    } else {
        CHECK((input[5] & (1u << input[6])) == 0);
        const Word result = link(system.data(), input[6]);
        Word* row = rows.data() + input[6] * 0x78 / 4;
        CHECK(result == row[0x44/4]);
        reply[2] = result != 0;
        const Word offsets[] = {0x28,0x2c,0x30,0x34,0x38,0x3c,0x40,0x44,0x54,0x58,0x5c};
        for (Word i = 0; i < 11; ++i) {
            const Word value = row[offsets[i]/4];
            reply[11+i] = (offsets[i] == 0x44 || offsets[i] == 0x5c) ? Word(value != 0) : value;
        }
        const Word capacity = row[0x58/4]; CHECK(capacity <= 17);
        const Word length = row[0x54/4]; CHECK(length <= capacity);
        if (length) std::memcpy(reply.data()+22, reinterpret_cast<const void*>(row[0x5c/4]), length*16);
    }
    __asm { fnsave fpu }
    reply[3] = round[0]; reply[4] = round[1];
    reply[5] = fpu.status & 0xffff; reply[6] = fpu.tags & 0xffff;
    std::memcpy(reply.data()+7, fpu.st[0], 10);
    reply[10] = event_count;
    for (Word i = 0; i < event_count; ++i) std::copy(events[i].begin(), events[i].end(), reply.begin()+90+i*5);
    for (Word i = 0; i < 3; ++i) {
        Word* group = rows.data() + i * 0x78 / 4 + 0x50 / 4;
        auto clear = reinterpret_cast<Clear>(const_cast<BYTE*>(image) + 0x4280);
        clear(group, 0);
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<const BYTE*>(module);
    object_table[0] = ptr(reinterpret_cast<const void*>(query));
    object_table[4] = ptr(reinterpret_cast<const void*>(position));
    object_table[6] = ptr(reinterpret_cast<const void*>(item_count));
    object_table[7] = ptr(reinterpret_cast<const void*>(item_at));
    object_table[12] = ptr(reinterpret_cast<const void*>(object_id));
    queue = ptr(queue_table.data()); queue_table[13] = ptr(reinterpret_cast<const void*>(classes));
    std::vector<Patch> patches;
    const Word opens[] = {0x2053b,0x205f5,0x20695,0x206ad,0x206d7,0x2071f,0x20754,0x20778,0x207aa,0x20804,0x208af,0x20923,0x2333f,0x23517,0x236a5,0x2376a,0x23e07};
    const Word texts[] = {0x20542,0x20550,0x2055e,0x205fc,0x2060a,0x20618,0x2069c,0x206b4,0x206de,0x206ec,0x206fa,0x20726,0x20734,0x20742,0x2075b,0x2077f,0x207b1,0x2080b,0x208b6,0x2092a,0x23346,0x2351e,0x2352c,0x236ac,0x236ba,0x236c8,0x236d6,0x23771,0x23e0e,0x23e1c,0x23e2a,0x23e38,0x23e46};
    const Word floats[] = {0x20549,0x20557,0x20603,0x20611,0x206e5,0x206f3};
    const Word unsigned_ints[] = {0x2072d,0x2073b,0x20762,0x20786,0x207b8,0x20812,0x2334d,0x23525,0x23533,0x236cf,0x23e23,0x23e3f};
    const Word signed_ints[] = {0x236b3,0x236c1,0x23e15,0x23e31};
    for (Word site : opens) patches.push_back(patch(site,0x2d360,ptr(reinterpret_cast<const void*>(log_call<0x2d360>))));
    for (Word site : texts) patches.push_back(patch(site,0x2ced0,ptr(reinterpret_cast<const void*>(log_call<0x2ced0>))));
    for (Word site : floats) patches.push_back(patch(site,0x2d250,ptr(reinterpret_cast<const void*>(log_call<0x2d250>))));
    for (Word site : unsigned_ints) patches.push_back(patch(site,0x2cfe0,ptr(reinterpret_cast<const void*>(log_call<0x2cfe0>))));
    for (Word site : signed_ints) patches.push_back(patch(site,0x2d0f0,ptr(reinterpret_cast<const void*>(log_call<0x2d0f0>))));
    patches.push_back(patch(0x2354e,0x2c8d0,ptr(reinterpret_cast<const void*>(get_queue))));
    patches.push_back(patch(0x23c80,0x2c8d0,ptr(reinterpret_cast<const void*>(get_queue))));
    CHECK(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    while (std::fread(input.data(), 4, input.size(), stdin) == input.size()) {
        Reply reply{};
        if (input[0] == 3) run_nested(reply); else if (input[0] == 2) run_neighbor(reply); else run(reply);
        CHECK(std::fwrite(reply.data(), 4, reply.size(), stdout) == reply.size());
    }
    CHECK(std::feof(stdin) && !std::ferror(stdin));
    for (auto it = patches.rbegin(); it != patches.rend(); ++it) restore(*it);
    return FreeLibrary(module) ? 0 : 5;
}
