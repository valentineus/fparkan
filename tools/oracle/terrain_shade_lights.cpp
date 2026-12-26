#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <vector>

// A bounded CShade registration fixture. Normalize only the two named
// managers and the two interfaces returned by each of their real QI calls.
using Word = std::uint32_t;
using Shade = std::array<Word, 0x1950 / 4>;
using Create = Word* (__stdcall*)(Word, const Word*, Word);
using Change = Word (__stdcall*)(Word*, Word*);
using Select = Word (__stdcall*)(Word*, Word, Word, Word, Word*, Word*, Word*);
using Append = Word (__thiscall*)(Word*, const Word*);
using Allocate = void* (__cdecl*)(size_t);
using Free = void (__cdecl*)(void*);
constexpr std::array<Word, 3> headers{0x18b0 / 4, 0x18bc / 4, 0x18c8 / 4};

template <typename T> static Word address(T* p) { return reinterpret_cast<Word>(p); }
struct Observation { Word iid; std::array<Word, 3> counts; Word previous; };
struct World {
    void** table;
    Shade* shade;
    std::vector<Observation>* observations;
    Word interface18, interface6, replacement, mode;
};

static Word __fastcall query(World* world, Word iid, Word* out) {
    if (world->shade) {
        const auto& s = *world->shade;
        world->observations->push_back({iid, {s[headers[0]+1], s[headers[1]+1], s[headers[2]+1]}, *out});
    }
    if (world->mode == 1) return 0;
    if (iid == 0x18) {
        *out = address(&world->interface18);
        if (world->replacement) (*world->shade)[headers[1]] = world->replacement;
    }
    else if (iid == 6) *out = address(&world->interface6);
    else return 0;
    return world->mode == 2 ? 0 : 1;
}

static void word(Word value) { std::printf(" %08x", value); }
static void counts(const Shade& shade, Word offset) {
    for (Word header : headers) word(shade[header + offset]);
}

static bool run(const BYTE* terrain) {
    const auto create = reinterpret_cast<Create>(terrain + 0x4bd40);
    const auto allocate = reinterpret_cast<Allocate>(terrain + 0x57f14);
    const auto free = reinterpret_cast<Free>(terrain + 0x579c0);
    const auto* table = reinterpret_cast<const Word*>(terrain + 0x65108);
    if (table[0x28/4] != address(terrain + 0x2a830) || table[0x2c/4] != address(terrain + 0x2aa60)) return false;
    const auto add = reinterpret_cast<Change>(table[0x28/4]);
    const auto remove = reinterpret_cast<Change>(table[0x2c/4]);
    Shade shade{};
    shade[0] = address(table);
    for (Word header : headers) {
        shade[header] = address(allocate(0x190));
        if (!shade[header]) return false;
        shade[header+2] = 100;
    }
    std::vector<Observation> observations;
    observations.reserve(202);
    std::array<void*, 1> query_table{reinterpret_cast<void*>(query)};
    std::array<World, 2> worlds{{
        {query_table.data(), nullptr, &observations, 0, 0, 0, 0},
        {query_table.data(), nullptr, &observations, 0, 0, 0, 0},
    }};
    std::array<Word*, 2> owners{
        create(0, nullptr, address(&worlds[0])), create(0, nullptr, address(&worlds[1]))
    };
    if (!owners[0] || !owners[1]) return false;
    for (auto& world : worlds) world.shade = &shade;
    auto normalize = [&](Word value, unsigned group) -> Word {
        if (!value) return 0;
        for (unsigned i=0; i<2; ++i) {
            const Word expected = group == 0 ? address(owners[i]) :
                group == 1 ? address(&worlds[i].interface18) : address(&worlds[i].interface6);
            if (value == expected) return i+1;
        }
        return 0xffffffffu;
    };
    auto item = [&](unsigned group, unsigned i) {
        const auto* data = reinterpret_cast<const Word*>(shade[headers[group]]);
        return normalize(data[i], group);
    };
    for (unsigned i=0; i<101; ++i) {
        const Word result = add(shade.data(), owners[i%2]);
        if (observations.size() != 2*(i+1)) return false;
        const auto& q18 = observations[2*i];
        const auto& q6 = observations[2*i+1];
        if (q18.iid != 0x18 || q6.iid != 6 || q18.previous || q6.previous) return false;
        std::printf("A"); word(i); word(result);
        counts(shade, 1); counts(shade, 2);
        for (Word n : q18.counts) word(n);
        for (Word n : q6.counts) word(n);
        for (unsigned group=0; group<3; ++group) word(item(group, i));
        std::puts("");
    }
    const Word result = remove(shade.data(), owners[0]);
    std::printf("R"); word(result); counts(shade, 1); counts(shade, 2); std::puts("");
    for (unsigned group=0; group<3; ++group) {
        std::printf("S"); word(group);
        for (unsigned i=0; i<101; ++i) word(item(group, i));
        std::puts("");
    }
    for (unsigned i=1; i<101; ++i) if (remove(shade.data(), owners[i%2]) != 100-i) return false;
    std::printf("Z"); counts(shade, 1); counts(shade, 2); std::puts("");
    auto* old = reinterpret_cast<Word*>(shade[headers[1]]);
    auto* replacement = static_cast<Word*>(allocate(120*4));
    if (!old || !replacement) return false;
    for (unsigned i=0; i<120; ++i) { old[i] = 0x12121212; replacement[i] = 0x34343434; }
    worlds[0].replacement = address(replacement);
    const Word rebound = add(shade.data(), owners[0]);
    std::printf("B"); word(rebound); counts(shade, 1); counts(shade, 2);
    word(old[0]); word(old[119]); word(item(1, 0)); word(replacement[119]); std::puts("");
    remove(shade.data(), owners[0]);
    free(old);
    worlds[0].replacement = 0;
    for (Word mode : {1u, 2u}) {
        worlds[0].mode = mode;
        const Word registered = add(shade.data(), owners[0]);
        std::printf("F"); word(mode); word(registered); counts(shade, 1); counts(shade, 2);
        for (unsigned group=0; group<3; ++group) word(item(group, 0));
        std::puts("");
        remove(shade.data(), owners[0]);
    }
    for (unsigned group=3; group>0; --group) free(reinterpret_cast<void*>(shade[headers[group-1]]));
    for (Word* owner : owners) { free(reinterpret_cast<void*>(owner[3])); free(owner); }
    return true;
}

struct SelectionEvent { bool filter; Word object, value, previous; };
struct SelectionFilter { void** table; Word value, id; };
struct SelectionWorld {
    void** table;
    Word id, owner, interface18;
    SelectionFilter* filter;
};
static Shade* selection_shade;
static std::vector<SelectionEvent>* selection_events;
static bool selection_record;
static Word selection_mode;

static Word __fastcall selection_query(SelectionWorld* world, Word iid, Word* out) {
    if (selection_record) {
        const Word prior = *out == address(selection_shade->data()) ? 1 : *out;
        selection_events->push_back({false, world->id, iid, prior});
    }
    if (iid == 0x0e) {
        *out = world->owner;
        return selection_mode != 1;
    }
    if (iid == 0x18) {
        if (selection_mode == 2) return 0;
        *out = address(&world->interface18);
        return 1;
    }
    if (iid == 6) {
        *out = address(world->filter);
        return selection_mode != 3;
    }
    return 0;
}

static Word __fastcall selection_class(SelectionFilter* filter) {
    if (selection_record)
        selection_events->push_back({true, filter->id, filter->value, 0});
    return filter->value;
}

static bool run_selection(const BYTE* terrain) {
    const auto create = reinterpret_cast<Create>(terrain + 0x4bd40);
    const auto allocate = reinterpret_cast<Allocate>(terrain + 0x57f14);
    const auto free = reinterpret_cast<Free>(terrain + 0x579c0);
    const auto add = reinterpret_cast<Change>(terrain + 0x2a830);
    const auto select = reinterpret_cast<Select>(terrain + 0x2abb0);
    const std::array<Word, 3> all{0x18b0 / 4, 0x18bc / 4, 0x18c8 / 4};
    const std::array<Word, 3> selected{0x18d4 / 4, 0x18e0 / 4, 0x18ec / 4};
    Shade shade{};
    shade[0] = address(terrain + 0x65108);
    for (Word header : all) {
        shade[header] = address(allocate(0x190));
        if (!shade[header]) return false;
        shade[header+2] = 100;
    }
    for (Word header : selected) {
        shade[header] = address(allocate(0x190));
        if (!shade[header]) return false;
        auto* data = reinterpret_cast<Word*>(shade[header]);
        for (Word i = 0; i < 100; ++i) data[i] = 0xcccccccc;
        shade[header+2] = 100;
    }
    std::array<void*, 1> query_table{reinterpret_cast<void*>(selection_query)};
    std::array<void*, 12> filter_table{};
    filter_table[11] = reinterpret_cast<void*>(selection_class);
    std::array<SelectionFilter, 3> filters{};
    std::array<SelectionWorld, 3> worlds{};
    std::array<Word*, 3> owners{};
    std::vector<SelectionEvent> events;
    selection_shade = &shade;
    selection_events = &events;
    selection_record = false;
    selection_mode = 0;
    for (Word i = 0; i < 3; ++i) {
        filters[i] = {filter_table.data(), std::array<Word, 3>{0, 7, 2}[i], i+1};
        worlds[i] = {query_table.data(), i+1, 0, 0, &filters[i]};
        owners[i] = create(0, nullptr, address(&worlds[i]));
        if (!owners[i]) return false;
        worlds[i].owner = address(owners[i]);
        owners[i][6] = std::array<Word, 3>{1, 1, 0}[i];
        owners[i][7] = std::array<Word, 3>{1, 0, 0}[i];
    }
    auto base = [&](Word value) {
        for (Word i = 0; i < 3; ++i) if (value == shade[selected[i]]) return 0xd0000000u+i;
        return value;
    };
    auto item = [&](Word group, Word value) {
        for (Word i = 0; i < 3; ++i) {
            const Word expected = group == 0 ? address(owners[i]) :
                group == 1 ? address(&worlds[i].interface18) : address(&filters[i]);
            if (value == expected) return i+1;
        }
        return value;
    };
    for (Word i : {0u, 1u, 2u, 0u}) add(shade.data(), owners[i]);
    std::array<Word, 3> outputs{0xfefefefe, 0xfefefefe, 0xfefefefe};
    auto run_case = [&](Word id, Word focus, Word flags, Word* a, Word* b, Word* c) {
        events.clear();
        selection_record = true;
        const Word result = select(shade.data(), focus, 0xdeadbeef, flags, a, b, c);
        selection_record = false;
        std::printf("C"); word(id); word(base(result));
        for (Word h : selected) word(base(shade[h+1]));
        for (Word h : selected) word(shade[h+2]);
        for (Word output : outputs) word(base(output));
        std::puts("");
        for (Word group = 0; group < 3; ++group) {
            const Word h = selected[group], count = shade[h+1], capacity = shade[h+2];
            std::printf("R"); word(group);
            if (count <= capacity && count <= 120) {
                const auto* data = reinterpret_cast<const Word*>(shade[h]);
                const Word shown = count + (count < 100 ? 1u : 0u);
                for (Word i = 0; i < shown; ++i) word(item(group, data[i]));
            }
            std::puts("");
        }
        for (const auto& event : events) {
            std::printf("%s", event.filter ? "F" : "Q");
            word(event.object); word(event.value); word(event.previous); std::puts("");
        }
    };
    Word* a = &outputs[0]; Word* b = &outputs[1]; Word* c = &outputs[2];
    run_case(0, 0, 0, a, b, c);
    run_case(1, address(&worlds[1].interface18), 0, a, b, c);
    run_case(2, address(&worlds[1].interface18), 2, a, b, c);
    filters[1].value = 0x80000007;
    run_case(3, address(&worlds[1].interface18), 2, a, b, c);
    filters[1].value = 7;
    run_case(4, address(&worlds[1]), 1, a, b, c);
    run_case(5, address(&worlds[1]), 3, a, a, a);
    run_case(6, address(&worlds[2]), 1, nullptr, nullptr, nullptr);
    selection_mode = 1;
    run_case(7, address(&worlds[0]), 1, a, b, c);
    selection_mode = 2;
    run_case(8, address(&worlds[0]), 1, a, b, c);
    selection_mode = 3;
    run_case(9, address(&worlds[0]), 1, &shade[0x18d8 / 4], nullptr, nullptr);
    selection_mode = 0;
    for (Word i = 0; i < 98; ++i) add(shade.data(), owners[0]);
    run_case(10, address(&worlds[1].interface18), 0, a, b, c);
    const auto append = reinterpret_cast<Append>(terrain + 0x2cca0);
    for (Word capacity : {1u, 0x40000000u, 0x80000000u, 0xc0000000u, 0x40000001u}) {
        auto* old = static_cast<Word*>(allocate(8));
        if (!old) return false;
        old[0] = 0xabcdef01;
        Word header[]{address(old), capacity, capacity};
        const Word value = 0x12345678;
        const Word result = append(header, &value);
        const auto* data = reinterpret_cast<const Word*>(header[0]);
        std::printf("D"); word(capacity); word(result); word(header[1]); word(header[2]);
        word(data[0]); word((capacity & 0x3fffffffu) ? data[1] : 0); std::puts("");
        free(reinterpret_cast<void*>(header[0]));
    }
    for (Word h : selected) free(reinterpret_cast<void*>(shade[h]));
    for (Word h : all) free(reinterpret_cast<void*>(shade[h]));
    for (Word* owner : owners) { free(reinterpret_cast<void*>(owner[3])); free(owner); }
    selection_shade = nullptr;
    selection_events = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 2 && argc != 3) || !load_gog_animesh_image(argv[1])) return 2;
    const auto* terrain = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    if (!terrain) return 3;
    if (argc == 3) return wcscmp(argv[2], L"--selection") == 0 && run_selection(terrain) ? 0 : 3;
    return run(terrain) ? 0 : 3;
}
