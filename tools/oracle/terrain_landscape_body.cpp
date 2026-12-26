// Terrain.dll RVA 0x13530 with the original ArealMap and AniMesh sphere calls.
// The request supplies geometry. Cell descriptors and their words are a test fixture.
#include "gog_animesh.h"
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
constexpr Word child_token = 0xc001c0de;
constexpr Word cells = 64;
constexpr Word capacity = 8;

struct Row {
    Word* data;
    Word count;
    Word limit;
};

struct FloatState {
    Word control, status, tags, pointers[4];
    BYTE registers[80];
    Word mxcsr;
};

static_assert(sizeof(void*) == 4 && sizeof(Row) == 12 && offsetof(FloatState, mxcsr) == 108);

struct Fixture {
    std::array<Word, 0x7bec / 4> landscape{};
    std::array<Word, 9> grid{};
    std::array<Row, cells> rows{};
    std::array<std::array<Word, capacity>, cells> data{};
    std::array<Word, 0x1e0 / 4> mesh{};
    std::array<Word, 12> scene_table{};
    std::array<Word, 4> area_table{};
    std::array<Word, 10> sphere_table{};
    Word scene{}, area{};
    Word stage{}, sphere_eax{}, count{};
    std::array<Word, 4> world_sphere{};
    std::array<Word, 5> order{};
};

static Fixture fixture;
using SceneEvent = Word(__stdcall*)(void*, void*, Word);
using Sphere = Word(__stdcall*)(void*, Word, Word*);
static SceneEvent area_event;
static Sphere sphere_event;

static void record(Word marker) {
    if (fixture.count >= fixture.order.size()) std::abort();
    fixture.order[fixture.count++] = marker;
}

static Word __stdcall area_notify(void* area, void* scene, Word event) {
    if (area != &fixture.area || scene != &fixture.scene || event != fixture.stage) std::abort();
    record(0x1354e);
    return area_event(area, scene, event);
}

static Word __fastcall scene_class(void* scene, Word) {
    if (scene != &fixture.scene) std::abort();
    record(0x13575);
    return 4;
}

static Word __fastcall scene_query(void* scene, Word iid, void** out) {
    if (scene != &fixture.scene || iid != 0x18) std::abort();
    record(0x13598);
    *out = fixture.mesh.data() + 1;
    return 0x80000000;
}

static Word __stdcall mesh_sphere(void* self, Word mode, Word* out) {
    if (self != fixture.mesh.data() + 1 || mode != 2) std::abort();
    record(0x13616);
    fixture.sphere_eax = sphere_event(self, mode, out);
    std::memcpy(fixture.world_sphere.data(), out, sizeof(fixture.world_sphere));
    return fixture.sphere_eax;
}

static Word apply(const BYTE* entry, void* parent, void* child, Word event, FloatState* fp) {
    alignas(16) BYTE saved[512];
    Word eax_out, stack_before, stack_after;
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        mov stack_before, esp
        push event
        push child
        push parent
        call entry
        mov stack_after, esp
        mov eax_out, eax
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    if (stack_before != stack_after) std::abort();
    return eax_out;
}

template<class Words>
static void print_words(const Words& words) {
    for (const Word word : words) std::printf(" %08x", word);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = load_gog_animesh_image(argv[1]);
    const auto terrain = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    const auto areal = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"ArealMap.dll"));
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !terrain || !areal || !ngi) return 3;
    const auto mesh = reinterpret_cast<const BYTE*>(image);
    const auto table = *reinterpret_cast<const Word*>(mesh + 0x200f4);
    if (*reinterpret_cast<const Word*>(table + 0x18) != reinterpret_cast<Word>(ngi + 0x23fc0)) return 4;
    area_event = reinterpret_cast<SceneEvent>(areal + 0x1f660);
    sphere_event = reinterpret_cast<Sphere>(mesh + 0x14580);

    std::array<Word, 45> input{};
    for (Word& word : input) if (scanf_s("%x", &word) != 1) return 5;
    if (input[4] != 8 || input[5] != 8 || input[6] != 0x0120 || input[7] != 0x0020 || input[8] != 0x1fa2) return 6;
    for (unsigned i = 0; i != 4; ++i) {
        if ((input[i] & 0x7f800000u) == 0x7f800000u) return 6;
    }
    fixture.grid[1] = input[0];
    fixture.grid[2] = input[1];
    fixture.grid[5] = input[2];
    fixture.grid[6] = input[3];
    fixture.grid[7] = input[4];
    fixture.grid[8] = input[5];
    fixture.landscape[0x7b5c / 4] = reinterpret_cast<Word>(fixture.grid.data());
    fixture.landscape[0x7b6c / 4] = reinterpret_cast<Word>(fixture.rows.data());
    fixture.landscape[0x7be8 / 4] = reinterpret_cast<Word>(&fixture.area);
    fixture.area = reinterpret_cast<Word>(fixture.area_table.data());
    fixture.area_table[0x0c / 4] = reinterpret_cast<Word>(area_notify);
    fixture.scene = reinterpret_cast<Word>(fixture.scene_table.data());
    fixture.scene_table[0] = reinterpret_cast<Word>(scene_query);
    fixture.scene_table[0x2c / 4] = reinterpret_cast<Word>(scene_class);
    fixture.mesh[1] = reinterpret_cast<Word>(fixture.sphere_table.data());
    fixture.sphere_table[0x24 / 4] = reinterpret_cast<Word>(mesh_sphere);
    std::memcpy(fixture.mesh.data() + 0x114 / 4, input.data() + 9, 16);
    for (Word row = 0; row != cells; ++row) {
        fixture.rows[row] = Row{fixture.data[row].data(), 0, capacity};
        for (Word slot = 0; slot != capacity; ++slot) fixture.data[row][slot] = 0x71000000 + row * 0x100 + slot;
    }
    fixture.rows[20].count = 4;
    const auto child = reinterpret_cast<Word>(&fixture.scene);
    fixture.data[20][1] = child;
    fixture.data[20][3] = child;
    std::printf("INPUT");
    print_words(input);
    std::puts("");

    const auto* errno_cell = reinterpret_cast<const Word*>(terrain + 0x73b9c);
    for (Word event = 0; event != 2; ++event) {
        fixture.stage = event;
        fixture.count = 0;
        std::memcpy(fixture.mesh.data() + 0x164 / 4, input.data() + 13 + event * 16, 64);
        FloatState fp{0x007f, input[6 + event], 0xffff, {}, {}, input[8]};
        const Word errno_before = *errno_cell;
        const Word eax = apply(terrain + 0x13530, fixture.landscape.data(), &fixture.scene, event, &fp);
        if (fixture.count != fixture.order.size()) return 7;
        std::printf("E");
        print_words(std::array<Word, 9>{event, eax, fp.control & 0xffff, fp.status & 0xffff,
                                       fp.tags & 0xffff, fp.mxcsr, errno_before, *errno_cell, fixture.sphere_eax});
        print_words(fixture.world_sphere);
        print_words(fixture.order);
        std::puts("");
        for (Word row = 0; row != cells; ++row) {
            const Row& actual = fixture.rows[row];
            if (actual.data != fixture.data[row].data() || actual.limit != capacity) return 8;
            std::printf("R");
            print_words(std::array<Word, 4>{event, row, actual.count, actual.limit});
            auto words = fixture.data[row];
            for (Word& word : words) if (word == child) word = child_token;
            print_words(words);
            std::puts("");
        }
    }
    std::puts("DONE 2");
    return 0;
}
