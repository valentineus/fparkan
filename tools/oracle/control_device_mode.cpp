// Native witness for Control.dll's mode dispatch, 0x2ed30 -> 0x2c2b0.
// Build from an x86 Native Tools prompt at the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/control_device_mode.obj tools/oracle/control_device_mode.cpp /link /OUT:target/oracle/control_device_mode.exe
// Pass the GOG Control.dll path and --witness, --batch, or --turret.

#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using OuterCall = Word (__stdcall*)(void*, Word, Word);
using InnerCall = Word (__fastcall*)(void*, Word, Word, Word*);

template<typename T> T read(const void* address, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(address) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* address, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(address) + offset, &value, sizeof(T));
}

constexpr unsigned row_bytes = 0x184;
constexpr unsigned guard_bytes = 16;
using Row = std::array<BYTE, row_bytes + guard_bytes>;
using Rows = std::array<Row, 2>;

struct LegacyX87 {
    Word control, status, tags;
    std::array<Word, 4> pointers;
    std::array<std::array<BYTE, 10>, 8> registers;
};
static_assert(sizeof(LegacyX87) == 108);

struct X87State {
    unsigned short control, status, full_tags;
    BYTE abridged_tags;
    std::array<std::array<BYTE, 10>, 8> registers;
    bool operator==(const X87State&) const = default;
};

X87State decode_fx(const BYTE* fx, const LegacyX87& legacy) {
    X87State result{};
    result.control = read<unsigned short>(fx, 0);
    result.status = read<unsigned short>(fx, 2);
    result.abridged_tags = read<BYTE>(fx, 4);
    result.full_tags = static_cast<unsigned short>(legacy.tags);
    for (unsigned index = 0; index < result.registers.size(); ++index) {
        std::memcpy(result.registers[index].data(), fx + 32 + index * 16, 10);
    }
    if (result.control != static_cast<unsigned short>(legacy.control) ||
        result.status != static_cast<unsigned short>(legacy.status)) {
        std::fputs("FXSAVE/FNSAVE control or status mismatch\n", stderr);
    }
    return result;
}

struct Fixture {
    std::array<BYTE, 0x44> outer{};
    std::array<BYTE, 0x5c8> owner{};
    Rows rows{};
    std::array<BYTE*, 2> table{};
    std::array<Word, 1> weapon_descriptor{19};
    std::array<Word, 1> pair_descriptor{2};

    bool init(BYTE* dll) {
        const auto* outer_vtable = dll + 0x3d1fc;
        const auto* owner_vtable = dll + 0x3d1b4;
        const auto* weapon_vtable = dll + 0x3cbd8;
        const auto* pair_vtable = dll + 0x3c448;
        if (read<const BYTE*>(outer_vtable, 0x18) != dll + 0x2ed30 ||
            read<const BYTE*>(owner_vtable, 0x1c) != dll + 0x2c2b0 ||
            read<const BYTE*>(weapon_vtable, 0x0c) != dll + 0x2a100 ||
            read<const BYTE*>(pair_vtable, 0x0c) != dll + 0x21090 ||
            read<const BYTE*>(weapon_vtable, 0x10) != dll + 0x21d00 ||
            read<const BYTE*>(pair_vtable, 0x10) != dll + 0x21d00) return false;
        write(outer.data(), 0, outer_vtable);
        write(outer.data(), 0x30, owner.data());
        write(owner.data(), 0, owner_vtable);
        write(owner.data(), 0x5b0, table.data());
        write(owner.data(), 0x5b4, Word{0}); // The selector does not check this count.
        table = {rows[0].data(), rows[1].data()};
        for (unsigned index = 0; index < rows.size(); ++index) {
            for (unsigned byte = 0; byte < rows[index].size(); ++byte)
                rows[index][byte] = static_cast<BYTE>(index * 53 + byte * 17 + 3);
            write(rows[index].data(), 0, index == 0 ? weapon_vtable : pair_vtable);
            write(rows[index].data(), 4, index == 0 ? Word{12} : Word{8});
            write(rows[index].data(), 0x48, index == 0 ? weapon_descriptor.data() : pair_descriptor.data());
            write(rows[index].data(), 0x34, Word{0x80200084} | index);
            write(rows[index].data(), 0x50, Word{1});
        }
        write(rows[0].data(), 0x78, Word{0x3f800000}); // Getter selector 9.
        write(rows[0].data(), 0x11c, Word{0x13579bdf});
        write(rows[0].data(), 0x170, Word{0x11223344});
        write(rows[0].data(), 0x17c, Word{0x2468ace0});
        write(rows[1].data(), 0x9c, Word{0x13579bdf});
        write(rows[1].data(), 0xa0, Word{0x2468ace0});
        return true;
    }
};

struct CallResult {
    Word eax;
    X87State before, after;
    Rows rows;
    bool owner_unchanged, outer_unchanged;
};

// The x87 host context is restored before executing any CRT code. Initialize
// all physical registers, including empty tags, for reproducible raw images.
CallResult call(Fixture& fixture, OuterCall outer, InnerCall inner, bool via_outer,
                Word row, Word request, unsigned depth) {
    alignas(16) BYTE host[512]{}, before_fx[512]{}, after_fx[512]{};
    LegacyX87 before_legacy{}, after_legacy{};
    const unsigned short control = 0x007f;
    const Word first = 0x3f800000, second = 0x80000000;
    const auto owner_before = fixture.owner;
    const auto outer_before = fixture.outer;
    __asm fxsave host
    __asm fninit
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fld1
    __asm fninit
    __asm fldcw control
    if (depth > 0) { __asm fld dword ptr first }
    if (depth > 1) { __asm fld dword ptr second }
    __asm fxsave before_fx
    __asm fnsave before_legacy
    __asm frstor before_legacy
    Word local = request;
    const Word eax = via_outer ? outer(fixture.outer.data(), row, request)
                               : inner(fixture.owner.data(), row, 0x600, &local);
    __asm fxsave after_fx
    __asm fnsave after_legacy
    __asm fxrstor host
    return {eax, decode_fx(before_fx, before_legacy), decode_fx(after_fx, after_legacy),
            fixture.rows, fixture.owner == owner_before, fixture.outer == outer_before};
}

void* callback_owner;
Word callback_count, callback_row, callback_selector, callback_value;

Word __fastcall relay_callback(void* owner, Word row, Word selector, Word* value) {
    callback_owner = owner;
    ++callback_count;
    callback_row = row;
    callback_selector = selector;
    callback_value = *value;
    *value = 0x12345678;
    return 0xdeadbeef;
}

bool witness(BYTE* dll) {
    Fixture fixture;
    if (!fixture.init(dll)) return false;
    const auto outer = reinterpret_cast<OuterCall>(dll + 0x2ed30);
    const auto inner = reinterpret_cast<InnerCall>(dll + 0x2c2b0);
    struct Case { const char* label; Word row, request, coefficient; unsigned depth; };
    constexpr Case cases[] = {
        {"weapon_repeat", 0, 1, 0x3f800000, 0},
        {"weapon_press", 0, 2, 0x3f800000, 1},
        {"weapon_hold", 0, 2, 0x3f800000, 2},
        {"weapon_release", 0, 0, 0x3f800000, 1},
        {"weapon_prime_negative_zero", 0, 0x1000, 0x80000000, 2},
        {"weapon_prime_snan", 0, 0x1000, 0x7f801234, 1},
        {"weapon_high", 0, 0x80000000, 0x3f800000, 0},
        {"pair_repeat", 1, 1, 0, 2},
        {"pair_press", 1, 2, 0, 1},
        {"pair_hold", 1, 2, 0, 0},
        {"pair_token", 1, 0x21, 0, 1},
        {"pair_1000", 1, 0x1000, 0, 2},
        {"pair_high", 1, 0xffffffff, 0, 0},
        {"pair_release", 1, 0, 0, 1},
    };
    bool valid = true;
    for (const auto& test : cases) {
        write(fixture.rows[0].data(), 0x78, test.coefficient);
        const auto initial = fixture.rows;
        const auto wrapped = call(fixture, outer, inner, true, test.row, test.request, test.depth);
        fixture.rows = initial;
        const auto direct = call(fixture, outer, inner, false, test.row, test.request, test.depth);
        const bool equal = wrapped.eax == direct.eax && wrapped.before == direct.before &&
            wrapped.after == direct.after && wrapped.rows == direct.rows && wrapped.owner_unchanged &&
            wrapped.outer_unchanged && direct.owner_unchanged && direct.outer_unchanged;
        const auto* row = wrapped.rows[test.row].data();
        std::printf("%s row=%u request=%08x eax=%08x inner=%08x mode=%08x flags=%08x "
                    "state=%08x step=%08x prime=%08x sw=%04x->%04x tags=%04x->%04x "
                    "ftw=%02x->%02x %s\n", test.label, test.row, test.request, wrapped.eax,
                    direct.eax, read<Word>(row, 0x50), read<Word>(row, 0x34),
                    read<Word>(row, test.row ? 0x9c : 0x11c),
                    read<Word>(row, test.row ? 0xa0 : 0x17c),
                    test.row ? Word{0} : read<Word>(row, 0x170),
                    wrapped.before.status, wrapped.after.status, wrapped.before.full_tags,
                    wrapped.after.full_tags, unsigned{wrapped.before.abridged_tags},
                    unsigned{wrapped.after.abridged_tags}, equal ? "ok" : "DIFF");
        valid &= equal;
    }
    // The unknown selector exits without dereferencing a row or output pointer.
    Word value = 0x87654321;
    const Word miss = inner(fixture.owner.data(), 0, 0x80000601, &value);
    const bool miss_ok = miss == 0x80000600 && value == 0x87654321;
    std::printf("selector_miss eax=%08x value=%08x %s\n", miss, value, miss_ok ? "ok" : "DIFF");
    valid &= miss_ok;

    // Replace only the owner dispatch table for this relay observation.
    const auto* real_owner_vtable = read<const BYTE*>(fixture.owner.data(), 0);
    std::array<const void*, 18> callback_vtable{};
    std::memcpy(callback_vtable.data(), real_owner_vtable, sizeof(callback_vtable));
    callback_vtable[7] = reinterpret_cast<const void*>(relay_callback);
    write(fixture.owner.data(), 0, callback_vtable.data());
    callback_count = 0;
    const Word relay = outer(fixture.outer.data(), 1, 0x87654321);
    write(fixture.owner.data(), 0, real_owner_vtable);
    const bool relay_ok = relay == 0xdeadbeef && callback_count == 1 &&
        callback_owner == fixture.owner.data() && callback_row == 1 &&
        callback_selector == 0x600 && callback_value == 0x87654321;
    std::printf("relay eax=%08x count=%u row=%u selector=%08x value=%08x %s\n", relay,
                callback_count, callback_row, callback_selector, callback_value, relay_ok ? "ok" : "DIFF");
    return valid && relay_ok;
}

constexpr Word weapon_rva = 0x3cbd8, pair_rva = 0x3c448;
constexpr Word weapon_descriptor_marker = 0x11110000, pair_descriptor_marker = 0x22220000;
constexpr unsigned max_steps = 6;

struct Request {
    Word row, mode;
};

struct BatchInput {
    Rows rows;
    Word count;
    std::array<Request, max_steps> requests;
    LegacyX87 stack;
};

struct WireX87 {
    Word control, status, full_tags, abridged_tags;
    std::array<std::array<BYTE, 10>, 8> registers;
};

struct BatchStep {
    Rows rows;
    Word eax;
    WireX87 stack;
};

using BatchOutput = std::array<BatchStep, max_steps>;
static_assert(sizeof(Rows) == 808);
static_assert(sizeof(BatchInput) == 968);
static_assert(sizeof(WireX87) == 96);
static_assert(sizeof(BatchStep) == 908);
static_assert(sizeof(BatchOutput) == 5448);

bool batch_case(BYTE* dll, const BatchInput& input, BatchOutput& output) {
    if (input.count == 0 || input.count > max_steps || input.stack.control != 0x007f ||
        read<Word>(input.rows[0].data(), 0) != weapon_rva ||
        read<Word>(input.rows[1].data(), 0) != pair_rva ||
        read<Word>(input.rows[0].data(), 0x48) != weapon_descriptor_marker ||
        read<Word>(input.rows[1].data(), 0x48) != pair_descriptor_marker) return false;
    for (unsigned index = 0; index < input.count; ++index)
        if (input.requests[index].row >= 2) return false;

    Fixture fixture;
    if (!fixture.init(dll)) return false;
    fixture.rows = input.rows;
    write(fixture.rows[0].data(), 0, dll + weapon_rva);
    write(fixture.rows[1].data(), 0, dll + pair_rva);
    write(fixture.rows[0].data(), 0x48, fixture.weapon_descriptor.data());
    write(fixture.rows[1].data(), 0x48, fixture.pair_descriptor.data());
    const auto owner_before = fixture.owner;
    const auto outer_before = fixture.outer;
    const auto outer = read<OuterCall>(read<const BYTE*>(fixture.outer.data(), 0), 0x18);
    alignas(16) BYTE host[512]{}, fx[512]{};
    LegacyX87 current = input.stack;
    __asm fxsave host
    __asm frstor current
    for (unsigned index = 0; index < input.count; ++index) {
        const auto& request = input.requests[index];
        auto& step = output[index];
        step.eax = outer(fixture.outer.data(), request.row, request.mode);
        __asm fxsave fx
        __asm fnsave current
        __asm frstor current
        const auto state = decode_fx(fx, current);
        step.stack = {state.control, state.status, state.full_tags, state.abridged_tags, state.registers};
        step.rows = fixture.rows;
        for (unsigned row = 0; row < step.rows.size(); ++row) {
            write(step.rows[row].data(), 0, row == 0 ? weapon_rva : pair_rva);
            write(step.rows[row].data(), 0x48, row == 0 ? weapon_descriptor_marker : pair_descriptor_marker);
        }
    }
    __asm fxrstor host
    return fixture.owner == owner_before && fixture.outer == outer_before &&
        read<const BYTE*>(fixture.rows[0].data(), 0) == dll + weapon_rva &&
        read<const BYTE*>(fixture.rows[1].data(), 0) == dll + pair_rva &&
        read<const Word*>(fixture.rows[0].data(), 0x48) == fixture.weapon_descriptor.data() &&
        read<const Word*>(fixture.rows[1].data(), 0x48) == fixture.pair_descriptor.data();
}

int run_batch(BYTE* dll) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    BatchInput input;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 5;
        if (bytes != sizeof(input)) return 6;
        BatchOutput output{};
        if (!batch_case(dll, input, output)) return 7;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

// The turret packet keeps semantic words only. All other native bytes,
// including the constructor's pointers and guard bytes, are checked in place.
constexpr unsigned turret_steps = 4, turret_row_bytes = 0x110;
struct TurretRow {
    Word mode, flags, raw[3], cache[3], elapsed, ec, f0, ready_word, current_tag;
};
struct TurretRequest { Word row, mode, via_outer; };
struct TurretInput {
    Word pattern;
    TurretRow rows[2];
    Word count;
    TurretRequest requests[turret_steps];
    Word miss_selector;
    LegacyX87 stack;
};
struct TurretStep { TurretRow rows[2]; Word eax; WireX87 stack; };
struct TurretOutput {
    TurretStep steps[turret_steps];
    Word miss_eax, miss_value;
    WireX87 miss_stack;
};
static_assert(sizeof(TurretRow) == 13 * 4 && sizeof(TurretInput) == 272);
static_assert(sizeof(TurretStep) == 204 && sizeof(TurretOutput) == 920);

using TurretDirect = Word (__thiscall*)(void*, Word);
using TurretRowImage = std::array<BYTE, turret_row_bytes>;

static void put_turret_row(TurretRowImage& image, const TurretRow& row) {
    write(image.data(), 0x50, row.mode);
    write(image.data(), 0x34, row.flags);
    for (unsigned i = 0; i < 3; ++i) {
        write(image.data(), 0x9c + i * 4, row.raw[i]);
        write(image.data(), 0xb8 + i * 4, row.cache[i]);
    }
    write(image.data(), 0xe4, row.elapsed);
    write(image.data(), 0xec, row.ec);
    write(image.data(), 0xf0, row.f0);
    write(image.data(), 0x2c, row.ready_word);
}

static TurretRow get_turret_row(const TurretRowImage& image, Word tag) {
    TurretRow row{};
    row.mode = read<Word>(image.data(), 0x50);
    row.flags = read<Word>(image.data(), 0x34);
    for (unsigned i = 0; i < 3; ++i) {
        row.raw[i] = read<Word>(image.data(), 0x9c + i * 4);
        row.cache[i] = read<Word>(image.data(), 0xb8 + i * 4);
    }
    row.elapsed = read<Word>(image.data(), 0xe4);
    row.ec = read<Word>(image.data(), 0xec);
    row.f0 = read<Word>(image.data(), 0xf0);
    row.ready_word = read<Word>(image.data(), 0x2c);
    row.current_tag = tag;
    return row;
}

static bool unchanged_turret_bytes(const TurretRowImage& before, const TurretRowImage& after) {
    for (unsigned i = 0; i < before.size(); ++i) {
        const bool writable = (i >= 0x34 && i < 0x38) || (i >= 0x50 && i < 0x54) ||
                              (i >= 0xec && i < 0xf4);
        if (!writable && before[i] != after[i]) {
            std::fprintf(stderr, "turret changed untouched byte +%02x: %02x -> %02x\n", i, before[i], after[i]);
            return false;
        }
    }
    return true;
}

static WireX87 turret_stack(const BYTE* fx, const LegacyX87& legacy) {
    const auto state = decode_fx(fx, legacy);
    return {state.control, state.status, state.full_tags, state.abridged_tags, state.registers};
}

static bool turret_case(BYTE* dll, const TurretInput& input, TurretOutput& output) {
    if (input.count > turret_steps || input.stack.control != 0x007f) return false;
    for (unsigned i = 0; i < input.count; ++i)
        if (input.requests[i].row >= 2 || input.requests[i].via_outer > 1) return false;
    if (!input.count) {
        switch (input.miss_selector) {
        case 0: case 2: case 0x601: case 0x701: case 0xffffffff: break;
        default: return false;
        }
    }
    const auto* outer_vtable = dll + 0x3d1fc;
    const auto* owner_vtable = dll + 0x3d1b4;
    const auto* turret_vtable = dll + 0x3caf8;
    if (read<const BYTE*>(outer_vtable, 0x18) != dll + 0x2ed30 ||
        read<const BYTE*>(owner_vtable, 0x1c) != dll + 0x2c2b0 ||
        read<const BYTE*>(turret_vtable, 0x0c) != dll + 0x28c10) return false;
    using Constructor = void* (__fastcall*)(void*);
    const auto ctor = reinterpret_cast<Constructor>(dll + 0x27050);
    const auto direct = reinterpret_cast<TurretDirect>(dll + 0x28c10);
    const auto outer_call = reinterpret_cast<OuterCall>(dll + 0x2ed30);
    const auto inner_call = reinterpret_cast<InnerCall>(dll + 0x2c2b0);
    std::array<TurretRowImage, 2> rows;
    std::array<Word, 2> tags{input.rows[0].current_tag, input.rows[1].current_tag};
    const auto tags_before = tags;
    std::array<BYTE*, 2> table{rows[0].data(), rows[1].data()};
    const auto table_before = table;
    std::array<BYTE, 0x5c8> owner{};
    std::array<BYTE, 0x34> outer{};
    write(owner.data(), 0, owner_vtable);
    write(owner.data(), 0x5b0, table.data());
    write(owner.data(), 0x5b4, Word{2});
    write(outer.data(), 0, outer_vtable);
    write(outer.data(), 0x30, owner.data());
    for (unsigned r = 0; r < rows.size(); ++r) {
        for (unsigned i = 0; i < rows[r].size(); ++i)
            rows[r][i] = static_cast<BYTE>(input.pattern + r * 53 + i * 17);
        if (ctor(rows[r].data()) != rows[r].data() ||
            read<const BYTE*>(rows[r].data(), 0) != turret_vtable ||
            read<Word>(rows[r].data(), 0xe8) != 0) return false;
        write(rows[r].data(), 0x48, &tags[r]);
        put_turret_row(rows[r], input.rows[r]);
    }
    const auto owner_before = owner;
    const auto outer_before = outer;
    alignas(16) BYTE host[512]{}, fx[512]{};
    LegacyX87 current = input.stack;
    __asm fxsave host
    __asm frstor current
    bool valid = true;
    for (unsigned i = 0; i < input.count && valid; ++i) {
        const auto before = rows;
        const auto& request = input.requests[i];
        auto& step = output.steps[i];
        step.eax = request.via_outer ? outer_call(outer.data(), request.row, request.mode)
                                     : direct(rows[request.row].data(), request.mode);
        __asm fxsave fx
        __asm fnsave current
        __asm frstor current
        step.stack = turret_stack(fx, current);
        for (unsigned r = 0; r < rows.size(); ++r) {
            valid &= unchanged_turret_bytes(before[r], rows[r]);
            step.rows[r] = get_turret_row(rows[r], tags[r]);
        }
        valid &= owner == owner_before && outer == outer_before && table == table_before && tags == tags_before;
    }
    // Selector misses are an independent native observation. The turret
    // setter and selector-0x600 Rust comparison do not implement this path.
    if (!input.count) {
        const auto before_miss = rows;
        Word miss_value = 0x87654321;
        output.miss_eax = inner_call(owner.data(), 0xffffffff, input.miss_selector, &miss_value);
        output.miss_value = miss_value;
        __asm fxsave fx
        __asm fnsave current
        output.miss_stack = turret_stack(fx, current);
        valid &= rows == before_miss;
    }
    __asm fxrstor host
    return valid && owner == owner_before && outer == outer_before && table == table_before && tags == tags_before;
}

static int run_turret(BYTE* dll) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    for (;;) {
        TurretInput input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 5;
        TurretOutput output{};
        if (size != sizeof(input) || !turret_case(dll, input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const auto library = map_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    });
    if (!library) return 2;
    const auto dll = reinterpret_cast<BYTE*>(library);
    if (std::wcscmp(argv[2], L"--batch") == 0) return run_batch(dll);
    if (std::wcscmp(argv[2], L"--turret") == 0) return run_turret(dll);
    if (std::wcscmp(argv[2], L"--witness") == 0) return witness(dll) ? 0 : 3;
    return 1;
}
