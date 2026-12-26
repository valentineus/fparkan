// Standalone test of one Control factory-2 row through append and INTO.
// From the x86 Native Tools prompt at the repository root:
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/control_weapon_reader.obj tools/oracle/control_weapon_reader.cpp /link /OUT:target/oracle/control_weapon_reader.exe
// Pass the absolute GOG Control.dll path. --batch and --profile exchange binary packets.

#include "gog_image.h"
#include <array>
#include <cerrno>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <initializer_list>
#include <io.h>

using Word = std::uint32_t;
using Factory = const void* (__thiscall*)(void*, Word, Word, const void*);
using Into = const void* (__thiscall*)(void*, Word, const void*);
using SetMode = void (__thiscall*)(void*, Word);
using GetValue = float (__thiscall*)(void*, Word);
using Destroy = void* (__thiscall*)(void*, Word);
using LoadPair = void (__thiscall*)(void*);

template<typename T> T read(const void* address, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(address) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* address, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(address) + offset, &value, sizeof(T));
}

struct Record {
    std::array<Word, 44> fixed{};
    std::array<Word, 3> tail{};
};

Record descriptor(Word tag, Word key, Word mode, Word charge, Word ammo, Word prime,
                  Word first, Word second) {
    Record output;
    output.fixed[0] = tag;
    output.fixed[1] = key;
    output.fixed[6] = mode;
    output.fixed[11] = ammo;
    output.fixed[12] = charge;
    output.fixed[20] = prime;
    output.fixed[43] = 2;
    output.tail = {first, second, 0};
    return output;
}

struct Fields {
    Word mode, flags, activation, primed, step, charge, ammo, map_count;
    bool operator==(const Fields&) const = default;
};

Fields fields(const void* device) {
    return {read<Word>(device, 0x50), read<Word>(device, 0x34), read<Word>(device, 0x11c),
            read<Word>(device, 0x170), read<Word>(device, 0x17c), read<Word>(device, 0x120),
            read<Word>(device, 0x124), read<Word>(device, 0x20)};
}

struct ReadObservation {
    Word selector;
    Word charge;
    Word ammo;
    bool rows_are_zero;
};

GetValue original_getter;
std::array<ReadObservation, 2> observations;
unsigned getter_count;

float __fastcall observe_reader_getter(void* device, void*, Word selector) {
    if (getter_count < observations.size()) {
        const auto value = fields(device);
        bool rows_are_zero = selector == 0 && value.map_count == 4;
        if (rows_are_zero) {
            const auto* rows = read<const Word*>(device, 0x12c);
            for (unsigned index = 0; index < value.map_count; ++index) rows_are_zero &= rows[index] == 0;
        }
        observations[getter_count] = {selector, value.charge, value.ammo, rows_are_zero};
    }
    ++getter_count;
    return original_getter(device, selector);
}

bool print(const char* event, const void* device, const Fields& expected, bool other_checks) {
    const auto value = fields(device);
    const bool ok = value == expected && other_checks;
    std::printf("%s\t%08x\t%08x\t%u\t%08x\t%08x\t%08x\t%08x\t%u\t%s\n",
                event, value.mode, value.flags, value.activation, value.primed, value.step,
                value.charge, value.ammo, value.map_count, ok ? "ok" : "diff");
    return ok;
}

bool map_rows(const void* device, const std::initializer_list<Word>& indices) {
    if (read<Word>(device, 0x20) != indices.size()) return false;
    const auto* map = read<const BYTE*>(device, 0x1c);
    const auto* state = read<const Word*>(device, 0x12c);
    unsigned i = 0;
    for (auto index : indices) {
        if (read<Word>(map, i * 0x14) != index || state[i] != 0) return false;
        ++i;
    }
    return true;
}

bool run_loader_entry(BYTE* dll, BYTE* device, const BYTE* vtable) {
    const auto load_pair = read<LoadPair>(vtable, 0x04);
    if (reinterpret_cast<const BYTE*>(load_pair) != dll + 0x296f0) return false;

    struct Pair { const char* label; BYTE archive; BYTE name; };
    constexpr Pair pairs[] = {
        {"loader_both_empty", 0, 0},
        {"loader_archive_empty", 0, 'n'},
        {"loader_name_empty", 'a', 0},
    };
    bool valid = true;
    for (const auto& pair : pairs) {
        write(device, 0x130, pair.archive);
        write(device, 0x150, pair.name);
        write(device, 0x11c, Word{3});
        write(device, 0x174, Word{0x3f400000});
        write(device, 0x178, Word{0xdeadbeef});
        std::array<BYTE, 0x184> expected;
        std::memcpy(expected.data(), device, expected.size());
        write(expected.data(), 0x11c, Word{2});

        unsigned short before, after;
        __asm fnstsw before
        load_pair(device);
        __asm fnstsw after
        valid &= print(pair.label, device, fields(expected.data()), before == after &&
                       std::memcmp(expected.data(), device, expected.size()) == 0);
    }
    return valid;
}

bool run(BYTE* dll) {
    alignas(16) std::array<BYTE, 0x640> owner{};
    std::array<BYTE*, 2> rows{};
    write(owner.data(), 0x5bc, rows.data());
    write(owner.data(), 0x5c4, Word{2});
    const auto append = reinterpret_cast<Factory>(dll + 0x2d4b0);
    const auto into = reinterpret_cast<Into>(dll + 0x2d890);
    const auto unchanged = 0xffff'ffffu;
    const Record root = descriptor(2, 3, unchanged, 0x3fa00000, 0x40600000, 0x3e800000, 7, 9);
    const Record replacement = descriptor(19, 11, unchanged, 0x3f000000, 0x40200000, 0x80000000, 4, 13);
    const Record explicit_mode = descriptor(2, 12, 0x200, 0x3f400000, 0x40b00000, 0x3f000000, 16, 18);
    const auto root_end = append(owner.data(), 0, 0, &root);
    auto* const device = rows[0];
    if (!device || read<Word>(owner.data(), 0x5c0) != 1) return false;
    const auto* vtable = read<const BYTE*>(device, 0);
    if (vtable != dll + 0x3cbd8 || read<const BYTE*>(vtable, 0x1c) != dll + 0x29650 ||
        read<const BYTE*>(vtable, 0x24) != dll + 0x29940) return false;
    const auto set_mode = read<SetMode>(vtable, 0x0c);
    const auto same_owner = [&] {
        return rows[0] == device && rows[1] == nullptr && read<Word>(owner.data(), 0x5c0) == 1 &&
            read<const BYTE*>(device, 0) == vtable && read<Word>(device, 4) == 3 &&
            read<Word>(device, 8) == 0 && read<Word>(device, 0x4c) == 0x3f800000;
    };
    bool valid = print("root", device, {0, 0, 2, 0, 0, 0x3fa00000, 4, 2},
                       root_end == &root + 1 && same_owner() && map_rows(device, {7, 9}));
    set_mode(device, 0x100);
    set_mode(device, 0x1000);
    write(device, 0x17c, Word{17});
    write(read<Word*>(device, 0x12c), 0, Word{123});
    std::array<const void*, 16> observed_vtable;
    for (unsigned i = 0; i < observed_vtable.size(); ++i) {
        observed_vtable[i] = read<const void*>(vtable, i * sizeof(void*));
    }
    original_getter = read<GetValue>(vtable, 0x10);
    observed_vtable[4] = reinterpret_cast<const void*>(observe_reader_getter);
    getter_count = 0;
    write(device, 0, observed_vtable.data());
    const auto end = into(owner.data(), 0, &replacement);
    write(device, 0, vtable);
    const auto& charge_read = observations[0];
    const auto& ammo_read = observations[1];
    const bool observed_order = getter_count == 2 && charge_read.selector == 1 &&
        charge_read.charge == 0x3fa00000 && charge_read.ammo == 4 && ammo_read.selector == 0 &&
        ammo_read.charge == 0x3f000000 && ammo_read.ammo == 4 && ammo_read.rows_are_zero;
    valid &= print("into_sentinel_new_tag", device, {0x100, 0x10000, 2, 0x3e800000, 17, 0x3f000000, 2, 4},
                   end == &replacement + 1 && same_owner() && read<const Record*>(device, 0x48) == &replacement &&
                   map_rows(device, {7, 9, 4, 13}) && observed_order);
    std::fprintf(stderr, "INTO calls=%u first=%u charge=%08x ammo=%u last=%u charge=%08x ammo=%u rows_zero=%u %s\n",
                 getter_count, charge_read.selector, charge_read.charge, charge_read.ammo,
                 ammo_read.selector, ammo_read.charge, ammo_read.ammo, unsigned{ammo_read.rows_are_zero},
                 observed_order ? "ok" : "diff");
    set_mode(device, 0x1000);
    valid &= print("prime_uses_replacement", device, {0x100, 0x10000, 2, 0x80000000, 0, 0x3f000000, 2, 4},
                   same_owner() && map_rows(device, {7, 9, 4, 13}));
    write(device, 0x17c, Word{23});
    const auto explicit_end = into(owner.data(), 0, &explicit_mode);
    valid &= print("into_explicit_mode", device, {0x200, 0x10000, 2, 0x80000000, 23, 0x3f400000, 6, 6},
                   explicit_end == &explicit_mode + 1 && same_owner() &&
                   map_rows(device, {7, 9, 4, 13, 16, 18}));
    Record missing_pair = explicit_mode;
    missing_pair.fixed[6] = unchanged;
    missing_pair.fixed[27] = 'a';
    set_mode(device, 0x100);
    write(device, 0x17c, Word{29});
    write(device, 0x174, Word{0x3f400000});
    const auto missing_end = into(owner.data(), 0, &missing_pair);
    valid &= print("changed_pair_missing_name", device,
                   {0x100, 0x410000, 2, 0x80000000, 29, 0x3f400000, 6, 8},
                   missing_end == &missing_pair + 1 && same_owner() &&
                   read<Word>(device, 0x174) == 0x3f400000 && map_rows(device, {7, 9, 4, 13, 16, 18, 16, 18}));
    Record equivalent_pair = missing_pair;
    equivalent_pair.fixed[27] = 'A';
    write(device, 0x34, Word{0x10000});
    write(device, 0x11c, Word{3});
    const auto equivalent_end = into(owner.data(), 0, &equivalent_pair);
    valid &= print("equal_pair_casefold", device, {0x100, 0x10000, 3, 0x80000000, 29, 0x3f400000, 6, 10},
                   equivalent_end == &equivalent_pair + 1 && same_owner() &&
                   read<Word>(device, 0x174) == 0x3f400000 &&
                   map_rows(device, {7, 9, 4, 13, 16, 18, 16, 18, 16, 18}));
    valid &= run_loader_entry(dll, device, vtable);
    return valid;
}

bool parse_word(const wchar_t* text, Word& word) {
    wchar_t* end = nullptr;
    errno = 0;
    const auto parsed = std::wcstoul(text, &end, 16);
    if (errno != 0 || end == text || *end != 0) return false;
    word = static_cast<Word>(parsed);
    return true;
}

bool run_prepared_projection(BYTE* dll, int count, wchar_t** arguments) {
    if (count < 6) return false;
    std::vector<Word> input(static_cast<std::size_t>(count));
    for (int index = 0; index < count; ++index) {
        if (!parse_word(arguments[index], input[static_cast<std::size_t>(index)])) return false;
    }
    const auto map_count = input.size() - 6;
    std::vector<Word> record(44 + map_count + 1);
    record[0] = 2;
    record[1] = input[0];
    record[6] = input[1];
    record[11] = input[2];
    record[12] = input[3];
    record[20] = input[4];
    record[43] = static_cast<Word>(map_count);
    for (std::size_t i = 0; i < map_count; ++i) record[44 + i] = input[6 + i];

    alignas(16) std::array<BYTE, 0x640> owner{};
    std::array<BYTE*, 2> rows{};
    write(owner.data(), 0x5bc, rows.data());
    write(owner.data(), 0x5c4, Word{2});
    const auto append = reinterpret_cast<Factory>(dll + 0x2d4b0);
    const auto end = append(owner.data(), 0, 0, record.data());
    const auto* device = rows[0];
    if (!device || read<Word>(owner.data(), 0x5c0) != 1) return false;
    const auto* map = read<const BYTE*>(device, 0x1c);
    const auto* state = read<const Word*>(device, 0x12c);
    bool matches = read<Word>(device, 0x20) == map_count && end == record.data() + record.size() &&
        read<Word>(device, 4) == input[0] && read<const BYTE*>(device, 0) == dll + 0x3cbd8;
    if (matches) {
        for (unsigned i = 0; i < map_count; ++i) {
            matches &= read<Word>(map, i * 0x14) == input[6 + i] && state[i] == 0;
        }
    }
    const auto mode = input[1] == 0xffff'ffff ? 0 : input[1];
    return print("prepared_projection", device, {mode, 0, 2, 0, 0, input[3], input[5],
                                                  static_cast<Word>(map_count)}, matches);
}

bool run_prepared_into_projection(BYTE* dll, Word key) {
    alignas(16) std::array<BYTE, 0x640> owner{};
    std::array<BYTE*, 2> rows{};
    write(owner.data(), 0x5bc, rows.data());
    write(owner.data(), 0x5c4, Word{2});
    const auto append = reinterpret_cast<Factory>(dll + 0x2d4b0);
    const auto into = reinterpret_cast<Into>(dll + 0x2d890);

    std::array<Word, 46> source{};
    source[0] = 2;
    source[1] = key;
    source[6] = 0xffff'ffff;
    source[11] = 0x42480000;
    source[12] = 0x41a00000;
    source[43] = 1;
    std::array<Word, 45> replacement{};
    replacement[0] = 2;
    replacement[6] = 0xffff'ffff;
    replacement[11] = 0x43960000;
    replacement[12] = 0x41a00000;
    const auto source_end = append(owner.data(), 0, 0, source.data());
    auto* const device = rows[0];
    if (!device || read<Word>(owner.data(), 0x5c0) != 1) return false;
    const auto* vtable = read<const BYTE*>(device, 0);
    if (vtable != dll + 0x3cbd8) return false;
    const auto set_mode = read<SetMode>(vtable, 0x0c);
    bool valid = print("prepared_into_source", device, {0, 0, 2, 0, 0, 0x41a00000, 50, 1},
                       source_end == source.data() + source.size() &&
                       read<Word>(device, 4) == key && map_rows(device, {0}));
    set_mode(device, 0x100);
    write(read<Word*>(device, 0x12c), 0, Word{1});
    const auto into_end = into(owner.data(), 0, replacement.data());
    valid &= print("prepared_into_replacement", device, {0x100, 0x10000, 3, 0, 0, 0x41a00000, 300, 1},
                   into_end == replacement.data() + replacement.size() && rows[0] == device &&
                   rows[1] == nullptr && read<Word>(owner.data(), 0x5c0) == 1 &&
                   read<const BYTE*>(device, 0) == vtable && read<Word>(device, 4) == key &&
                   map_rows(device, {0}));
    return valid;
}

using StackRegisters = std::array<std::array<BYTE, 10>, 8>;

struct X87Image {
    Word control, status, tags;
    std::array<Word, 4> pointers;
    StackRegisters registers;
};

struct BatchInput {
    Word charge, ammo, prior_rows, added_rows, status, tags, current_tag;
    StackRegisters registers;
};

struct BatchOutput {
    Word charge, ammo, mode, flags, activation, primed, step, rows;
    Word rows_are_zero, status, tags, route_ok;
    StackRegisters registers;
};

static_assert(sizeof(X87Image) == 108);
static_assert(sizeof(BatchInput) == 108);
static_assert(sizeof(BatchOutput) == 128);

bool batch_case(BYTE* dll, const BatchInput& input, BatchOutput& output) {
    if (input.prior_rows > 4 || input.added_rows > 4 ||
        (input.current_tag != 2 && input.current_tag != 19)) return false;

    const auto append = reinterpret_cast<Factory>(dll + 0x2d4b0);
    const auto into = reinterpret_cast<Into>(dll + 0x2d890);
    std::array<Word, 49> source{}, replacement{};
    source[0] = 2;
    source[1] = 3;
    source[6] = 0xffff'ffff;
    source[11] = 0x40600000;
    source[12] = 0x3fa00000;
    source[43] = input.prior_rows;
    replacement[0] = input.current_tag;
    replacement[6] = 0xffff'ffff;
    replacement[11] = input.ammo;
    replacement[12] = input.charge;
    replacement[43] = input.added_rows;
    for (unsigned row = 0; row < input.prior_rows; ++row) source[44 + row] = row;
    for (unsigned row = 0; row < input.added_rows; ++row) replacement[44 + row] = 4 + row;

    alignas(16) std::array<BYTE, 0x640> owner{};
    std::array<BYTE*, 2> rows{};
    write(owner.data(), 0x5bc, rows.data());
    write(owner.data(), 0x5c4, Word{2});
    const auto source_end = append(owner.data(), 0, 0, source.data());
    auto* const device = rows[0];
    if (!device || read<Word>(owner.data(), 0x5c0) != 1 ||
        source_end != source.data() + 45 + input.prior_rows) return false;
    const auto* vtable = read<const BYTE*>(device, 0);
    if (vtable != dll + 0x3cbd8) return false;
    const auto set_mode = read<SetMode>(vtable, 0x0c);
    set_mode(device, 0x100);
    write(device, 0x17c, Word{0x13579bdf});
    auto* prior_state = read<Word*>(device, 0x12c);
    for (unsigned row = 0; row < input.prior_rows; ++row) prior_state[row] = 0xff00'0000 | row;

    X87Image image{0x007f, input.status, input.tags, {}, input.registers};
    alignas(16) BYTE host[512];
    __asm fxsave host
    __asm frstor image
    const auto end = into(owner.data(), 0, replacement.data());
    __asm fnsave image
    __asm fxrstor host

    const auto value = fields(device);
    const auto* states = read<const Word*>(device, 0x12c);
    bool all_clear = true;
    for (unsigned row = 0; row < value.map_count; ++row) all_clear &= states[row] == 0;
    const bool route_ok = end == replacement.data() + 45 + input.added_rows &&
        rows[0] == device && rows[1] == nullptr && read<Word>(owner.data(), 0x5c0) == 1 &&
        read<const BYTE*>(device, 0) == vtable && read<Word>(device, 4) == 3 &&
        read<Word>(device, 8) == 0 && read<Word>(device, 0x4c) == 0x3f800000 &&
        read<const Word*>(device, 0x48) == replacement.data();
    output = {value.charge, value.ammo, value.mode, value.flags, value.activation, value.primed,
              value.step, value.map_count, Word{all_clear}, image.status & 0xffff,
              image.tags & 0xffff, Word{route_ok}, image.registers};
    const auto destroy = read<Destroy>(vtable, 0);
    destroy(device, 1);
    return true;
}

int run_batch(BYTE* dll) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    BatchInput input;
    BatchOutput output;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 5;
        if (bytes != sizeof(input) || !batch_case(dll, input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

// CWeapon stores word 24 from the BULL root profile. Check both ends
// independently, without pretending to create a projectile in a live world.
static bool profile_case(BYTE* dll, const std::array<Word, 4>& input, std::array<Word, 4>& output) {
    using Query = Word (__fastcall*)(void*, Word, const void**);
    using Profile = Word (__stdcall*)(const void*, Word, const void**);
    using Property = Word (__stdcall*)(void*, Word, Word, const BYTE**);
    const auto [tag, prior, profile_word, descriptor_word] = input;
    if (tag != 2 && tag != 30) return false;

    alignas(16) std::array<BYTE, 0x640> projectile{};
    std::array<Word, 27> profile{};
    profile[24] = profile_word;
    write(projectile.data(), 4, dll + 0x3d254);
    write(projectile.data(), 0x46c, profile.data());
    write(projectile.data(), 0x4d0, ~profile_word);
    const void* provider = nullptr;
    const auto query = reinterpret_cast<Query>(dll + 0x76f0);
    if (query(projectile.data() + 0x14, 0x16, &provider) != 1 || provider != projectile.data() + 4) return false;
    const auto getter = read<Profile>(read<const BYTE*>(provider, 0), 0x14);
    const void* result = nullptr;
    if (getter != reinterpret_cast<Profile>(dll + 0x31af0) || getter(provider, 0x11, &result) != 1 ||
        result != profile.data() || read<Word>(projectile.data(), 0x4d0) != ~profile_word) return false;
    output[0] = read<Word>(result, 0x60);

    alignas(16) std::array<BYTE, 0x640> owner{};
    std::array<BYTE*, 2> rows{};
    write(owner.data(), 0x5bc, rows.data());
    write(owner.data(), 0x5c4, Word{2});
    std::array<Word, 45> initial{};
    initial[0] = tag;
    initial[1] = 13;
    initial[6] = 0xffffffff;
    initial[24] = descriptor_word;
    const auto append = reinterpret_cast<Factory>(dll + 0x2d4b0);
    const auto into = reinterpret_cast<Into>(dll + 0x2d890);
    const auto property = reinterpret_cast<Property>(dll + 0x2e580);
    if (append(owner.data(), 0, 0, initial.data()) != initial.data() + initial.size() || !rows[0]) return false;
    auto* const device = rows[0];
    const auto read_flags = [&](Word& destination) {
        const BYTE* address = nullptr;
        if (rows[0] != device || property(owner.data() + 8, 0, 0x64, &address) != 1 ||
            address != device + 0x9c) return false;
        destination = read<Word>(address, 0x60);
        return true;
    };
    bool ok = read_flags(output[1]);
    write(device, 0xfc, prior);
    auto empty = initial;
    empty[24] = ~descriptor_word;
    ok &= into(owner.data(), 0, empty.data()) == empty.data() + empty.size() && read_flags(output[2]);
    auto missing = empty;
    std::memcpy(missing.data() + 27, "objects.rlb", sizeof("objects.rlb"));
    std::memcpy(missing.data() + 35, "zz_fparkan_absent_7ec3", sizeof("zz_fparkan_absent_7ec3"));
    ok &= into(owner.data(), 0, missing.data()) == missing.data() + missing.size() && read_flags(output[3]);
    read<Destroy>(read<const BYTE*>(device, 0), 0)(device, 1);
    return ok;
}

static int run_profiles(BYTE* dll) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    std::array<Word, 4> input, output;
    for (;;) {
        const auto count = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) return std::fflush(stdout) ? 5 : 0;
        if (count != sizeof(input) || !profile_case(dll, input, output)) return 6;
        if (std::fwrite(output.data(), sizeof(output), 1, stdout) != 1) return 5;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc < 2) {
        std::fputs("Usage: control_weapon_reader.exe <GOG Control.dll> [--batch | --profile | --into <key> | key mode ammo charge prime expected_ammo [maps...]]\n", stderr);
        return 1;
    }
    std::vector<wchar_t> absolute;
    const auto file = open_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    }, absolute);
    if (!file) return 2;
    const auto library = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!library) {
        std::fprintf(stderr, "Control dependencies could not be loaded, error=%lu\n", GetLastError());
        return 3;
    }
    const auto dll = reinterpret_cast<BYTE*>(library);
    if (argc == 3 && std::wcscmp(argv[2], L"--batch") == 0) return run_batch(dll);
    const unsigned short control = 0x007f;
    unsigned short old;
    __asm fnstcw old
    __asm fldcw control
    if (argc == 3 && std::wcscmp(argv[2], L"--profile") == 0) {
        const int status = run_profiles(dll);
        __asm fldcw old
        return status;
    }
    std::puts("stage\tmode\tflags\tactivation\tprimed\tstep\tcharge\tammo\tmap_rows\tresult");
    bool ok;
    if (argc == 2) {
        ok = run(dll);
    } else if (argc == 4 && std::wcscmp(argv[2], L"--into") == 0) {
        Word key;
        ok = parse_word(argv[3], key) && run_prepared_into_projection(dll, key);
    } else {
        ok = run_prepared_projection(dll, argc - 2, argv + 2);
    }
    __asm fldcw old
    return ok ? 0 : 4;
}
