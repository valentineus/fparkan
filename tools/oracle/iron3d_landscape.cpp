// iron3d.dll RVA 0x81ae0, standalone x86 oracle.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\iron3d_landscape.cpp /Fo:target\tmp\iron3d-landscape.obj /Fe:target\tmp\iron3d-landscape.exe
// target\tmp\iron3d-landscape.exe "C:\GOG Games\Parkan - Iron Strategy\iron3d.dll" --stdio
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Area = std::array<Word, 7>;
struct Request {
    Word initial_provider, query_write, query_eax, method_eax, resolved;
    std::array<Word, 6> initial_area;
    Word query_mask;
    std::array<Word, 4> query_values;
    Word query_swap, method_mask;
    std::array<Word, 5> method_values;
};
struct Call {
    Word target, object, first, second;
    Area area;
};
struct Response {
    Word eax, calls;
    Area area;
    Word table_a_slot, table_b_slot;
    Call query, method;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 92 && sizeof(Response) == 132);

static Request input;
static Response output;
static Area area;
static Word scene, provider_a, provider_b;
static std::array<Word, 5> table_a, table_b;
static unsigned char* image;

static void check(bool ok) {
    if (!ok) std::abort();
}
static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word provider(Word selector) {
    switch (selector) {
    case 0: return 0;
    case 1: return address(&provider_a);
    case 2: return address(&provider_b);
    default: std::abort();
    }
}
static Word normalized_provider(Word p) {
    if (!p) return 0;
    if (p == address(&provider_a)) return 0x60000;
    if (p == address(&provider_b)) return 0x61000;
    std::abort();
}
static Area normalized_area() {
    Area result = area;
    result[2] = normalized_provider(result[2]);
    return result;
}

static Word __stdcall method_a(Word object, void* first, void* second);
static Word __stdcall method_b(Word object, void* first, void* second);
static Word normalized_target(Word target) {
    if (target == reinterpret_cast<Word>(method_a)) return 0x90010;
    if (target == reinterpret_cast<Word>(method_b)) return 0x90020;
    std::abort();
}
static Word run_method(Word target, Word object, void* first, void* second) {
    check(output.calls == 1 && (object == address(&provider_a) || object == address(&provider_b)));
    check(first == image + 0x104208 && second == image + 0x104214);
    output.method = {target, normalized_provider(object), 0x10104208, 0x10104214, normalized_area()};
    ++output.calls;
    constexpr unsigned slots[] = {1, 2, 3, 4, 6};
    for (unsigned i = 0; i < std::size(slots); ++i) {
        if (input.method_mask & (1u << i)) {
            area[slots[i]] = i == 1 ? provider(input.method_values[i]) : input.method_values[i];
        }
    }
    return input.method_eax;
}
static Word __stdcall method_a(Word object, void* first, void* second) {
    return run_method(0x90010, object, first, second);
}
static Word __stdcall method_b(Word object, void* first, void* second) {
    return run_method(0x90020, object, first, second);
}
static Word __fastcall query(Word* object, Word id, Word* out) {
    check(output.calls == 0 && object == &scene && id == 0x13 && out == &area[2]);
    output.query = {0x90000, 0x40000, id, 0x30008, normalized_area()};
    ++output.calls;
    if (input.query_write) {
        check(input.query_write <= 3);
        *out = provider(input.query_write - 1);
    }
    constexpr unsigned slots[] = {1, 3, 4, 5};
    for (unsigned i = 0; i < std::size(slots); ++i) {
        if (input.query_mask & (1u << i)) area[slots[i]] = input.query_values[i];
    }
    if (input.query_swap) {
        table_a[4] = reinterpret_cast<Word>(method_b);
        table_b[4] = reinterpret_cast<Word>(method_a);
    }
    return input.query_eax;
}

static bool run() {
    if (input.initial_provider > 2 || input.query_write > 3 || input.query_swap > 1 ||
        (input.query_mask & ~15u) || (input.method_mask & ~31u) ||
        ((input.method_mask & 2) && input.method_values[1] > 2)) return false;
    output = {};
    area = {input.initial_area[0], input.initial_area[1], provider(input.initial_provider),
            input.initial_area[2], input.initial_area[3], input.initial_area[4], input.initial_area[5]};
    table_a = {0, 0, 0, 0, reinterpret_cast<Word>(method_a)};
    table_b = {0, 0, 0, 0, reinterpret_cast<Word>(method_b)};
    provider_a = address(table_a.data());
    provider_b = address(table_b.data());
    const Word scene_table[] = {reinterpret_cast<Word>(query)};
    scene = address(scene_table);
    std::array<Word, 8> game{};
    std::array<Word, 0xae4 / 4> state{};
    game[7] = address(state.data());
    state[0xae0 / 4] = address(&scene);
    const auto game_before = game;
    const auto state_before = state;
    Word& global = *reinterpret_cast<Word*>(image + 0x10a5f8);
    const Word previous = global;
    global = address(game.data());
    using Bind = Word(__thiscall*)(Word*, Word);
    output.eax = reinterpret_cast<Bind>(image + 0x81ae0)(area.data(), input.resolved);
    check(global == address(game.data()) && game == game_before && state == state_before);
    global = previous;
    check(scene == address(scene_table) && scene_table[0] == reinterpret_cast<Word>(query));
    check(provider_a == address(table_a.data()) && provider_b == address(table_b.data()));
    for (unsigned i = 0; i < 4; ++i) check(!table_a[i] && !table_b[i]);
    check(output.calls == 1 || output.calls == 2);
    output.area = normalized_area();
    output.table_a_slot = normalized_target(table_a[4]);
    output.table_b_slot = normalized_target(table_b[4]);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xd1, 0xdc, 0x4e, 0xa8, 0x53, 0x5e, 0x20, 0x69, 0xb0, 0xa0, 0x5c, 0x9e, 0x8b, 0xe2, 0x72, 0x4d,
        0xd4, 0x38, 0xba, 0x44, 0xcc, 0xa7, 0xa8, 0x30, 0x07, 0xd8, 0xb2, 0xe5, 0x0f, 0x9e, 0x35, 0xfa};
    image = reinterpret_cast<unsigned char*>(map_gog_image(argv[1], 1175552, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    if (std::fflush(stdout)) return 6;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
