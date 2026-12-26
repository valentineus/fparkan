// Build x86 with MSVC /std:c++17 /Od /EHsc. Pass GOG AniMesh.dll.
// Stdin and stdout are fixed-size little-endian packets as in node_visibility/tests.rs.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Query = Word (__stdcall*)(Word*, Word);
using Property = Word (__stdcall*)(Word*, Word, Word, Word**);
using Lifecycle = Word (__stdcall*)(Word*, Word, Word, Word);

struct Image {
    Word control, status, tags, pointers[4];
    BYTE st[80];
};
static_assert(sizeof(Image) == 108);

// Request 29 words, up to 12 events of 25 words, then 40 state words.
using Request = std::array<Word, 29>;
using Response = std::array<Word, 341>;
static Query first_query, count_query;
static Property property_query;
static Lifecycle lifecycle_query;
static BYTE* control;
static Word* owner;
static Response* response;
static Word event_count, depth;
static bool nested;

static void pack_stack(Word* out, const Image& image) {
    out[0] = (image.status & 0xffffu) | (image.tags << 16);
    std::memcpy(out + 1, image.st, sizeof(image.st));
}
static Image snapshot() {
    alignas(16) Image image{};
    __asm {
        fnsave image
        frstor image
    }
    return image;
}
static void record(Word kind, Word a, Word b, Word c) {
    if (event_count >= 12) std::abort();
    Word* out = response->data() + 1 + (event_count++) * 25;
    out[0] = kind; out[1] = a; out[2] = b; out[3] = c;
    pack_stack(out + 4, snapshot());
}
static void visibility(Word ordinal, Word show) {
    const auto entry = control + 0x11920;
    Word* const self = owner;
    ++depth;
    __asm {
        push show
        push ordinal
        mov ecx, self
        mov eax, entry
        call eax
    }
    // The direct 0xfca0 call has returned. For class 9 it changes no x87 state.
    record(5, ordinal, 0, 0);
    --depth;
}
static Word __stdcall first(Word* model, Word component) {
    const Word result = first_query(model, component);
    record(1, component, result, 0);
    return result;
}
static Word __stdcall count(Word* model, Word component) {
    const Word result = count_query(model, component);
    record(2, component, result, 0);
    return result;
}
static Word __stdcall property(Word* model, Word id, Word selector, Word** out) {
    const Word result = property_query(model, id, selector, out);
    if (!result || !*out) std::abort();
    record(3, id, selector, **out);
    return result;
}
static Word __stdcall lifecycle(Word* model, Word id, Word mode, Word mask) {
    record(4, id, mode, mask);
    const Word result = lifecycle_query(model, id, mode, mask);
    if (nested && depth == 1 && id == 0) visibility(1, 0);
    return result;
}

static bool run(const Request& q, Response& out, BYTE* ani) {
    if (q[0] > 1 || q[8] > 1 || q[9] > 1 || q[10] > 1 || (q[27] != 9 && q[27] != 3))
        return false;
    std::array<Word, 0x600 / 4> self{};
    std::array<Word, 0x200 / 4> model{};
    std::array<Word, 2 * (0x130 / 4)> nodes{};
    std::array<Word, 2 * (0x2c / 4)> rows{};
    std::array<std::array<Word, 3>, 2> descriptors{};
    descriptors[0][2] = q[18]; descriptors[1][2] = q[19];
    std::array<Word, 27> profile{};
    profile[0] = 0x3f800000; profile[26] = 0x457a0000;
    std::array<Word, 4> visible{0xfeedface, 0xfeedface, 0xfeedface, 0xfeedface};
    Word visible_count = 0;
    std::array<std::uint16_t, 38> directory;
    directory.fill(0xffff);
    for (Word i = 0; i < 2; ++i) {
        directory[i * 19 + 4] = static_cast<std::uint16_t>(i);
        directory[i * 19 + 9] = static_cast<std::uint16_t>(1 - i);
    }
    std::array<Word, 34> slots{};
    slots[12] = q[14]; slots[13] = q[15]; slots[29] = q[16]; slots[30] = q[17];
    struct Directory { std::uint16_t* rows; Word unused; Word* slots; };
    Directory dir{directory.data(), 0, slots.data()};
    for (Word i = 0; i < 2; ++i) {
        Word* node = nodes.data() + i * (0x130 / 4);
        node[0] = q[6 + i]; node[0x08 / 4] = i; node[0x14 / 4] = q[4 + i];
        node[0x1c / 4] = q[8 + i]; node[0x12c / 4] = reinterpret_cast<Word>(&dir);
        auto* bytes = reinterpret_cast<BYTE*>(node);
        bytes[0x110] = 1;
        bytes[0x111] = (q[4 + i] >> 2) & 1;
        bytes[0x112] = (q[4 + i] >> 3) & 1;
        bytes[0x113] = (q[4 + i] >> 4) & 1;
        Word* row = rows.data() + i * (0x2c / 4);
        row[0] = reinterpret_cast<Word>(descriptors[i].data());
        row[0x20 / 4] = q[20 + i]; row[0x28 / 4] = q[2 + i];
    }
    visible[0] = reinterpret_cast<Word>(nodes.data());
    visible[1] = reinterpret_cast<Word>(nodes.data() + 0x130 / 4);
    for (Word i = 0; i < 2; ++i) {
        const Word* node = nodes.data() + i * (0x130 / 4);
        if (!*(reinterpret_cast<const BYTE*>(node) + 0x111))
            visible[visible_count++] = reinterpret_cast<Word>(node);
    }
    std::array<Word, 16> vtable{};
    vtable[0x0c / 4] = reinterpret_cast<Word>(&property);
    vtable[0x20 / 4] = reinterpret_cast<Word>(&lifecycle);
    vtable[0x38 / 4] = reinterpret_cast<Word>(&first);
    vtable[0x3c / 4] = reinterpret_cast<Word>(&count);
    model[0] = reinterpret_cast<Word>(vtable.data());
    model[0x158 / 4] = q[11]; model[0x15c / 4] = q[12]; model[0x160 / 4] = q[13];
    model[0x1a8 / 4] = reinterpret_cast<Word>(nodes.data()); model[0x1ac / 4] = 2;
    model[0x1b8 / 4] = reinterpret_cast<Word>(visible.data());
    model[0x1bc / 4] = visible_count; model[0x1c0 / 4] = 3;
    self[0x20 / 4] = reinterpret_cast<Word>(model.data()); self[0x50 / 4] = q[27];
    self[0x1a8 / 4] = self[0x354 / 4] = self[0x358 / 4] = 0x3f800000;
    self[0x46c / 4] = reinterpret_cast<Word>(profile.data()); self[0x470 / 4] = q[28];
    self[0x55c / 4] = reinterpret_cast<Word>(rows.data()); self[0x560 / 4] = 2;
    self[0x530 / 4] = q[22]; self[0x534 / 4] = q[23];
    self[0x538 / 4] = q[24]; self[0x4d8 / 4] = q[25];
    const auto before_self = self;
    const auto before_model = model;
    const auto before_rows = rows;
    const auto before_nodes = nodes;
    auto& scratch = *reinterpret_cast<Word*>(ani + 0x25e84);
    const Word old_scratch = scratch;
    scratch = q[26];
    owner = self.data(); response = &out; event_count = 0; depth = 0; nested = q[10] != 0;
    Image initial{};
    initial.control = 0x007f; initial.tags = 0xffff;
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        frstor initial
    }
    visibility(q[0], q[1]);
    alignas(16) Image final_image{};
    __asm {
        fnsave final_image
        fxrstor saved
    }
    const Word final_scratch = scratch;
    scratch = old_scratch;
    auto expected_self = before_self;
    for (unsigned off : {0x4d8u, 0x530u, 0x534u, 0x538u}) expected_self[off / 4] = self[off / 4];
    auto expected_model = before_model;
    expected_model[0x1bc / 4] = model[0x1bc / 4];
    auto expected_rows = before_rows;
    auto expected_nodes = before_nodes;
    Word derived[2]{};
    for (Word i = 0; i < 2; ++i) {
        expected_rows[i * (0x2c / 4) + 0x28 / 4] = rows[i * (0x2c / 4) + 0x28 / 4];
        Word* dst = expected_nodes.data() + i * (0x130 / 4);
        const Word* src = nodes.data() + i * (0x130 / 4);
        dst[0x14 / 4] = src[0x14 / 4];
        const auto* bytes = reinterpret_cast<const BYTE*>(src) + 0x110;
        std::memcpy(reinterpret_cast<BYTE*>(dst) + 0x110, bytes, 4);
        std::memcpy(&derived[i], bytes, 4);
    }
    if ((q[27] == 9 && self != expected_self) || model != expected_model ||
        rows != expected_rows || nodes != expected_nodes || (final_image.control & 0xffffu) != 0x007f)
        return false;
    out[0] = event_count;
    Word* state = out.data() + 301;
    state[0] = self[0x530 / 4]; state[1] = self[0x534 / 4];
    state[2] = self[0x538 / 4]; state[3] = self[0x4d8 / 4];
    for (Word i = 0; i < 2; ++i) {
        state[4 + i] = rows[i * (0x2c / 4) + 0x28 / 4];
        state[6 + i] = nodes[i * (0x130 / 4) + 0x14 / 4];
        state[8 + i] = derived[i];
    }
    state[10] = model[0x1bc / 4]; state[11] = model[0x1c0 / 4];
    if (visible[2] != 0xfeedface || visible[3] != 0xfeedface) return false;
    for (Word i = 0; i < visible.size(); ++i) {
        if (i >= model[0x1bc / 4]) { state[12 + i] = 0xfeedface; continue; }
        const Word pointer = visible[i];
        if (pointer == 0xfeedface) state[12 + i] = pointer;
        else if (pointer == reinterpret_cast<Word>(nodes.data())) state[12 + i] = 0;
        else if (pointer == reinterpret_cast<Word>(nodes.data() + 0x130 / 4)) state[12 + i] = 1;
        else return false;
    }
    state[16] = final_scratch; state[17] = self[0x470 / 4];
    state[18] = model[0x1fc / 4];
    pack_stack(state + 19, final_image);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    auto* ani = reinterpret_cast<BYTE*>(module);
    control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control) return 4;
    first_query = reinterpret_cast<Query>(ani + 0x5780);
    count_query = reinterpret_cast<Query>(ani + 0x57c0);
    property_query = reinterpret_cast<Property>(ani + 0x51f0);
    lifecycle_query = reinterpret_cast<Lifecycle>(ani + 0x5500);
    for (;;) {
        Request request;
        const size_t read = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(request)) return 5;
        Response result{};
        if (!run(request, result, ani) || std::fwrite(result.data(), 1, sizeof(result), stdout) != sizeof(result))
            return 6;
    }
    return 0;
}
