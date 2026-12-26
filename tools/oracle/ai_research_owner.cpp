// Normal Win32 loading of the GOG AI DLL and its research owner leaves.
#include "gog_image.h"
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;

struct Owner {
    std::array<Word, 2> before;
    std::array<Word, 0x2c / 4> words;
    std::array<Word, 2> after;
};

struct Request {
    Word refresh;
    Word candidates;
    Word incoming_eax;
    Word with_parent;
    Owner initial;
};

struct Reply {
    std::array<Word, 6> eax;
    Owner constructed;
    Owner parent_set;
    Owner destroyed;
    Owner table_released;
};

struct SuperAi {
    std::array<Word, (0x40c - 8) / 4> before;
    Owner research;
    std::array<Word, (0x8b0 - 0x40c - 0x2c - 8) / 4> after;
};

static_assert(sizeof(void*) == 4 && sizeof(Request) == 76 && sizeof(Reply) == 264);
static_assert(sizeof(SuperAi) == 0x8b0);
static_assert(offsetof(SuperAi, research) + offsetof(Owner, words) == 0x40c);

static constexpr Word ImageBase = 0x10000000;
static constexpr Word Table = ImageBase + 0x34684;
static constexpr Word TestOwner = 0x05100000;
static constexpr Word TestParent = 0x05110000;
static constexpr Word TestRefreshRows = 0x05120000;
static constexpr Word TestCandidates = 0x05130000;
static constexpr Word TestTrf = 0x05140000;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static void check(bool ok) { if (!ok) std::abort(); }

// The null branch of the 10c10 leaf modifies only AL.
static Word call_with_eax(const BYTE* method, Word* owner, Word incoming) {
    Word result;
    __asm {
        mov eax, incoming
        mov ecx, owner
        call method
        mov result, eax
    }
    return result;
}

static Owner normalize(const Owner& raw, const BYTE* image, Word parent, Word refresh_table,
                       Word candidates) {
    Owner owner = raw;
    check(owner.words[0] == ptr(image + 0x34684));
    owner.words[0] = Table;
    if (parent != 0) {
        check(owner.words[0x28 / 4] == parent);
        owner.words[0x28 / 4] = TestParent;
    }
    if (refresh_table != 0) {
        check(owner.words[8 / 4] == refresh_table);
        owner.words[8 / 4] = TestRefreshRows;
    }
    if (candidates != 0 && owner.words[0x1c / 4] == candidates)
        owner.words[0x1c / 4] = TestCandidates;
    return owner;
}

static bool run(const BYTE* image, const Request& request, Reply& reply) {
    if (request.refresh > 0xff || request.candidates > 1 || request.with_parent > 1)
        return false;
    using Construct = Word(__fastcall*)(Word*);
    using SetParent = Word(__thiscall*)(Word*, Word);
    using Allocate = void*(__cdecl*)(std::size_t);
    using GetTrf = Word(__stdcall*)(SuperAi*);
    const auto construct = reinterpret_cast<Construct>(image + 0x10480);
    const auto set_parent = reinterpret_cast<SetParent>(image + 0x10e30);
    const auto allocate = reinterpret_cast<Allocate>(image + 0x1d6a0);
    const Word get_slot = *reinterpret_cast<const Word*>(image + 0x341b8 + 0x28);
    check(get_slot == ptr(image + 0x1f90));
    const auto get_trf = reinterpret_cast<GetTrf>(get_slot);
    SuperAi super_ai{};
    super_ai.before[0] = ptr(image + 0x341b8);
    auto& owner = super_ai.research;
    owner = request.initial;
    check(construct(owner.words.data()) == ptr(owner.words.data()));
    reply.eax[0] = TestOwner;
    reply.constructed = normalize(owner, image, 0, 0, 0);

    std::array<Word, 4> parent{};
    const Word native_parent = request.with_parent != 0 ? ptr(parent.data()) : 0;
    check(set_parent(owner.words.data(), native_parent) == native_parent);
    reply.eax[1] = native_parent != 0 ? TestParent : 0;
    reply.parent_set = normalize(owner, image, native_parent, 0, 0);

    // 104b0 owns these allocations. The TRF word points to a separate object.
    std::array<Word, 0x80 / 4> trf{};
    const Word refresh_rows = request.refresh != 0 ? ptr(allocate(0x1800)) : 0;
    const Word candidate_rows = request.candidates != 0 ? ptr(allocate(0x2000)) : 0;
    check(request.refresh == 0 || refresh_rows != 0);
    check(request.candidates == 0 || candidate_rows != 0);
    owner.words[8 / 4] = refresh_rows;
    owner.words[0x1c / 4] = candidate_rows;
    owner.words[0x20 / 4] = ptr(trf.data());
    auto& flags = owner.words[0x24 / 4];
    flags = (flags & ~0xffu) | request.refresh;
    check(get_trf(&super_ai) == ptr(trf.data()));
    reply.eax[4] = TestTrf;
    reply.eax[2] = call_with_eax(image + 0x104b0, owner.words.data(), request.incoming_eax);
    reply.destroyed = normalize(owner, image, native_parent, refresh_rows, candidate_rows);
    check(owner.words[0x20 / 4] == 0 && owner.words[0x1c / 4] == 0);
    reply.eax[5] = get_trf(&super_ai);

    const Word standalone_rows = request.refresh != 0 ? ptr(allocate(0x1800)) : 0;
    check(request.refresh == 0 || standalone_rows != 0);
    owner.words[8 / 4] = standalone_rows;
    reply.eax[3] = call_with_eax(image + 0x10c10, owner.words.data(), request.incoming_eax);
    reply.table_released = normalize(owner, image, native_parent, standalone_rows, 0);
    return true;
}

struct ConstructorMemory {
    std::array<Word, 2> before;
    std::array<Word, 0x8b0 / 4> words;
    std::array<Word, 2> after;
};

struct ConstructorReply {
    std::array<Word, 3> eax;
    std::array<ConstructorMemory, 3> states;
};

static_assert(sizeof(ConstructorMemory) == 2240 && sizeof(ConstructorReply) == 6732);

static bool run_constructors(const BYTE* image, const ConstructorMemory& request,
                             ConstructorReply& reply) {
    using Construct = Word(__fastcall*)(Word*);
    struct Component {
        Word offset;
        Word method;
    };
    struct TableCell {
        Word offset;
        Word table;
        unsigned stage;
    };
    constexpr std::array<Component, 3> components = {{{0, 0x2800}, {8, 0x11920}, {0x7c, 0x57f0}}};
    constexpr std::array<TableCell, 7> tables = {{
        {0, 0x34210, 0}, {0x18, 0x3429c, 1}, {0x2c, 0x342d0, 1}, {0x8c, 0x344bc, 2},
        {0xa0, 0x344cc, 2}, {0x40c, 0x34684, 2}, {0x83c, 0x344dc, 2},
    }};
    ConstructorMemory object = request;
    for (unsigned stage = 0; stage < components.size(); ++stage) {
        const auto& component = components[stage];
        Word* const current = &object.words[component.offset / 4];
        const auto construct = reinterpret_cast<Construct>(image + component.method);
        check(construct(current) == ptr(current));
        reply.eax[stage] = TestOwner + component.offset;
        auto& capture = reply.states[stage];
        capture = object;
        for (const auto& table : tables) {
            if (table.stage <= stage) {
                auto& word = capture.words[table.offset / 4];
                check(word == ptr(image + table.table));
                word = ImageBase + table.table;
            }
        }
    }
    return true;
}

struct WorldState {
    Word world, count, ready;
    std::array<Word, 64> players;
    std::array<BYTE, 20> row_flags;
};

struct WorldStartReply {
    std::array<Word, 5> eax;
    std::array<WorldState, 5> states;
};

static_assert(sizeof(WorldState) == 288 && sizeof(WorldStartReply) == 1460);

static bool run_world_start(const BYTE* image, const Word& incoming, WorldStartReply& reply) {
    const auto* terrain = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    check(terrain != nullptr);
    const auto* terrain_world = reinterpret_cast<const Word*>(terrain + 0x71a80);
    const auto* terrain_ready = reinterpret_cast<const Word*>(terrain + 0x71a84);
    const auto* ai_world = reinterpret_cast<const Word*>(image + 0x55560);
    const auto* ai_ready = image + 0x555e0;
    check(*terrain_ready == 0 && *ai_ready == 0);

    enum class Operation { Start, Cache, Clear, RepeatClear, Restart };
    constexpr std::array operations = {Operation::Start, Operation::Cache, Operation::Clear,
                                       Operation::RepeatClear, Operation::Restart};
    constexpr Word globals_start = 0x55234;
    constexpr Word normalized_world = 0x05200000;
    std::array<BYTE, 0x555e4 - globals_start> before{};
    Word world = 0;
    for (unsigned i = 0; i < operations.size(); ++i) {
        const auto operation = operations[i];
        const bool start = operation == Operation::Start || operation == Operation::Restart;
        const bool clear = operation == Operation::Clear || operation == Operation::RepeatClear;
        std::memcpy(before.data(), image + globals_start, before.size());
        const Word eax = call_with_eax(image + (clear ? 0xfa60 : 0xf980), nullptr, incoming);
        if (operation == Operation::Start) world = *terrain_world;
        check(world != 0 && *terrain_ready == 1 && *terrain_world == world);
        if (start) {
            check(eax == ptr(image + 0x55374));
            reply.eax[i] = ImageBase + 0x55374;
        } else {
            reply.eax[i] = eax;
        }
        auto& state = reply.states[i];
        check(*ai_ready == (clear ? 0 : 1));
        check(*ai_world == (clear ? 0 : world));
        state.world = *ai_world != 0 ? normalized_world : 0;
        state.ready = *ai_ready;
        state.count = *reinterpret_cast<const Word*>(image + 0x55380);
        std::memcpy(state.players.data(), image + 0x55398, sizeof(state.players));
        for (unsigned entry = 0; entry < state.row_flags.size(); ++entry)
            state.row_flags[entry] = image[globals_start + entry * 0x10];

        for (unsigned byte = 0; byte < before.size(); ++byte) {
            const Word rva = globals_start + byte;
            const bool alias = (rva >= 0x55560 && rva < 0x55564) || rva == 0x555e0;
            const bool records = (rva >= 0x55380 && rva < 0x55384) ||
                                 (rva >= 0x55398 && rva < 0x55498) ||
                                 (byte < 20 * 0x10 && byte % 0x10 == 0);
            const bool can_write = (start && (alias || records)) ||
                                   (operation == Operation::Clear && alias);
            if (!can_write) check(image[rva] == before[byte]);
        }
    }
    check(call_with_eax(image + 0xfa60, nullptr, incoming) == 0);
    const Word table = *reinterpret_cast<const Word*>(world);
    check(table == ptr(terrain + 0x64628));
    const Word slot = *reinterpret_cast<const Word*>(table + 4);
    check(slot == ptr(terrain + 0x167d0));
    using Release = Word(__fastcall*)(Word);
    check(reinterpret_cast<Release>(slot)(world) == 0);
    check(*terrain_ready == 0);
    return true;
}

template<class Input, class Output>
static int process_packets(const BYTE* image, bool (*step)(const BYTE*, const Input&, Output&)) {
    for (;;) {
        Input request{};
        const auto size = std::fread(&request, 1, sizeof(request), stdin);
        if (size == 0 && std::feof(stdin)) return 0;
        if (size != sizeof(request)) return 5;
        Output reply{};
        if (!step(image, request, reply)) return 6;
        if (std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool constructors = std::wcscmp(argv[2], L"--ctor-stdio") == 0;
    const bool world_start = std::wcscmp(argv[2], L"--world-start-stdio") == 0;
    if (!constructors && !world_start && std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> expected = {
        0xc1, 0x9c, 0xd6, 0xcd, 0x31, 0xcd, 0x28, 0x96,
        0xf8, 0xc4, 0xba, 0x0f, 0x0e, 0x70, 0x0d, 0xd3,
        0x40, 0x8a, 0xec, 0x81, 0x82, 0xda, 0xaf, 0x48,
        0x63, 0xd9, 0x8a, 0x7d, 0x23, 0x3a, 0x2a, 0xbc,
    };
    std::vector<wchar_t> path;
    const HANDLE checked = open_gog_image(argv[1], 364544, expected, path);
    if (checked == nullptr) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    const DWORD load_error = GetLastError();
    CloseHandle(checked);
    if (module == nullptr) {
        std::fprintf(stderr, "AI.dll: loader error %lu\n", load_error);
        return 4;
    }
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    const auto* image = reinterpret_cast<const BYTE*>(module);
    int result;
    if (world_start) {
        result = process_packets(image, run_world_start);
    } else if (constructors) {
        result = process_packets(image, run_constructors);
    } else {
        result = process_packets(image, run);
    }
    if (!FreeLibrary(module)) return 8;
    return result;
}
