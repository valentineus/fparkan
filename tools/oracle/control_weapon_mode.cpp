// From an x86 Native Tools prompt at the repository root:
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/control_weapon_mode.obj tools/oracle/control_weapon_mode.cpp /link /OUT:target/oracle/control_weapon_mode.exe
// PowerShell:
// .\target\oracle\control_weapon_mode.exe 'C:\GOG Games\Parkan - Iron Strategy\Control.dll'

#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using SetMode = void (__thiscall*)(void*, Word);
using GetValue = float (__thiscall*)(void*, Word);
using ConstructWeapon = void* (__thiscall*)(void*);
using SetTableSelector = Word (__fastcall*)(void*, Word, Word, const Word*);

namespace {

constexpr unsigned mode_offset = 0x50;
constexpr unsigned flags_offset = 0x34;
constexpr unsigned activation_offset = 0x11c;
constexpr unsigned prime_value_offset = 0x170;
constexpr unsigned step_offset = 0x17c;
constexpr unsigned coefficient9_offset = 0x54 + 9 * sizeof(Word);

template<typename T> T read(const void* object, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(object) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* object, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(object) + offset, &value, sizeof(T));
}

struct State {
    Word mode;
    Word flags;
    Word activation;
    Word primed;
    Word step;

    bool operator==(const State&) const = default;
};

State snapshot(const void* object) {
    return {read<Word>(object, mode_offset), read<Word>(object, flags_offset),
            read<Word>(object, activation_offset), read<Word>(object, prime_value_offset),
            read<Word>(object, step_offset)};
}

void assign(void* object, const State& state) {
    write(object, mode_offset, state.mode);
    write(object, flags_offset, state.flags);
    write(object, activation_offset, state.activation);
    write(object, prime_value_offset, state.primed);
    write(object, step_offset, state.step);
}

GetValue native_getter;

struct Observation {
    const void* object;
    Word selector;
    State state;
    unsigned calls;
};

Observation observation{};

float __fastcall record_getter(void* object, void*, Word selector) {
    observation.object = object;
    observation.selector = selector;
    observation.state = snapshot(object);
    ++observation.calls;
    return selector == 9 ? native_getter(object, selector) : 0.0f;
}

struct Case {
    const char* name;
    Word request;
    Word coefficient9;
    State before;
    State expected;
    bool reads_getter;
    unsigned exceptions = 0;
};

constexpr Word sentinel = 0xdecafbad;
constexpr State off{0, 0x8080'0040, 0x24, sentinel, 0x0102'0304};
constexpr State firing{0x100, 0x8081'0040, 3, sentinel, 0};
constexpr State latched{0x1000, 0x8080'0040, 0x24, sentinel, 0x0102'0304};

constexpr Case cases[] = {
    {"unchanged_off", 0, 0x3e800000, off, off, false},
    {"press", 0x100, 0x3e800000, off, firing, false},
    {"unchanged_press", 0x100, 0x3e800000, firing, firing, false},
    {"release", 0, 0x3e800000, firing, {0, 0x8081'0040, 3, sentinel, 0}, false},
    {"mode_200", 0x200, 0x3e800000, off, {0x200, 0x8081'0040, 3, sentinel, 0}, false},
    {"raw_dword", 0xffff'ffff, 0x3e800000, off, {0xffff'ffff, 0x8081'0040, 3, sentinel, 0}, false},
    {"prime_positive", 0x1000, 0x3e800000, off, {0, 0x8080'0040, 2, 0x3e800000, 0}, true},
    {"prime_held", 0x1000, 0xbf000000, firing, {0x100, 0x8081'0040, 2, 0xbf000000, 0}, true},
    {"prime_equal", 0x1000, 0x80000000, latched, {0x1000, 0x8080'0040, 2, 0x80000000, 0}, true},
    {"prime_repeated", 0x1000, 0, {0x100, 0x8081'0040, 2, 0, 0}, {0x100, 0x8081'0040, 2, 0, 0}, true},
    {"prime_subnormal", 0x1000, 1, off, {0, 0x8080'0040, 2, 1, 0}, true, 0x02},
    {"prime_infinity", 0x1000, 0x7f800000, off, {0, 0x8080'0040, 2, 0x7f800000, 0}, true},
    {"prime_quiet_nan", 0x1000, 0x7fc01234, off, {0, 0x8080'0040, 2, 0x7fc01234, 0}, true},
    {"prime_signaling_nan", 0x1000, 0x7f801234, off, {0, 0x8080'0040, 2, 0x7fc01234, 0}, true, 0x01},
};

bool run_constructor(BYTE* dll, const BYTE* vtable, BYTE fill) {
    alignas(16) std::array<BYTE, 0x190> object;
    object.fill(fill);
    const auto constructor = reinterpret_cast<ConstructWeapon>(dll + 0x294c0);
    const auto output = constructor(object.data());
    const auto state = snapshot(object.data());
    const bool correct = output == object.data() && read<BYTE*>(object.data(), 0) == vtable &&
        state == State{0, 0, 2, 0, 0};
    std::printf("constructor_%02x\tfactory\t-\t%08x\t%08x\t%08x\t%08x\t%08x\t-\t-\t-\t%s\n",
                unsigned{fill}, state.mode, state.flags, state.activation, state.primed, state.step,
                correct ? "ok" : "diff");
    return correct;
}

bool run_case(const Case& entry, BYTE* factory_vtable, SetMode set_mode, bool observe) {
    const std::array<BYTE*, 5> observed_vtable{
        nullptr, nullptr, nullptr, reinterpret_cast<BYTE*>(set_mode),
        reinterpret_cast<BYTE*>(record_getter),
    };
    alignas(16) std::array<BYTE, 0x190> object;
    for (unsigned i = 0; i < object.size(); ++i) {
        object[i] = static_cast<BYTE>(i ^ 0x5a);
    }
    const void* vtable = observe ? static_cast<const void*>(observed_vtable.data()) : factory_vtable;
    write(object.data(), 0, vtable);
    write(object.data(), coefficient9_offset - sizeof(Word), Word{0x40800000});
    write(object.data(), coefficient9_offset, entry.coefficient9);
    write(object.data(), coefficient9_offset + sizeof(Word), Word{0x41000000});
    assign(object.data(), entry.before);
    auto expected = object;
    assign(expected.data(), entry.expected);

    observation = {};
    __asm fnclex
    set_mode(object.data(), entry.request);
    unsigned short status;
    __asm fnstsw status
    __asm fnclex
    const auto actual = snapshot(object.data());
    const unsigned expected_calls = observe && entry.reads_getter ? 1u : 0u;
    const unsigned exceptions = status & 0x3f;
    bool correct = object == expected && observation.calls == expected_calls && exceptions == entry.exceptions;
    if (expected_calls != 0) {
        correct = correct && observation.object == object.data() && observation.selector == 9 &&
            observation.state == State{entry.before.mode, entry.before.flags, 2, entry.before.primed, 0};
    }
    std::printf("%s\t%s\t%08x\t%08x\t%08x\t%08x\t%08x\t%08x\t%u\t%u\t%02x\t%s\n",
                entry.name, observe ? "observed" : "factory", entry.request,
                actual.mode, actual.flags, actual.activation, actual.primed, actual.step,
                observation.calls, observation.selector, exceptions, correct ? "ok" : "diff");
    return correct;
}

bool run_table_route(BYTE* dll, BYTE* vtable) {
    alignas(16) std::array<BYTE, 0x5b8> receiver{};
    alignas(16) std::array<std::array<BYTE, 0x190>, 2> devices{};
    const std::array<BYTE*, 2> rows{devices[0].data(), devices[1].data()};
    for (auto* device : rows) {
        write(device, 0, vtable);
        assign(device, off);
    }
    write(rows[0], coefficient9_offset, Word{0x80000000});
    write(receiver.data(), 0x5b0, rows.data());
    write(receiver.data(), 0x5b4, Word{2});
    const auto receiver_before = receiver;
    auto expected = devices;
    const auto write_mode = reinterpret_cast<SetTableSelector>(dll + 0x2c2b0);
    const Word press = 0x100;
    const Word prime = 0x1000;
    const auto press_result = write_mode(receiver.data(), 1, 0x600, &press);
    assign(expected[1].data(), firing);
    const bool press_ok = (press_result & 0xff) == 1 && devices == expected && receiver == receiver_before;
    const auto prime_result = write_mode(receiver.data(), 0, 0x600, &prime);
    assign(expected[0].data(), State{0, off.flags, 2, 0x80000000, 0});
    const bool prime_ok = (prime_result & 0xff) == 1 && devices == expected && receiver == receiver_before;
    const auto print_row = [](const char* label, Word request, const State& state, bool correct) {
        std::printf("%s\ttable\t%08x\t%08x\t%08x\t%08x\t%08x\t%08x\t-\t-\t-\t%s\n",
                    label, request, state.mode, state.flags, state.activation, state.primed,
                    state.step, correct ? "ok" : "diff");
    };
    print_row("table_row_1_press", press, snapshot(rows[1]), press_ok);
    print_row("table_row_0_prime", prime, snapshot(rows[0]), prime_ok);
    return press_ok && prime_ok;
}

} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) {
        std::fputs("Usage: control_weapon_mode.exe <GOG Control.dll>\n", stderr);
        return 1;
    }
    const auto image = map_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    });
    if (!image) {
        std::fputs("Cannot map Control.dll with known GOG SHA-256\n", stderr);
        return 2;
    }
    auto* dll = reinterpret_cast<BYTE*>(image);
    auto* vtable = dll + 0x3cbd8;
    const auto setter = read<SetMode>(vtable, 0x0c);
    native_getter = read<GetValue>(vtable, 0x10);
    if (reinterpret_cast<BYTE*>(setter) != dll + 0x2a100 ||
        reinterpret_cast<BYTE*>(native_getter) != dll + 0x21d00) {
        std::fputs("Unexpected factory-2 setter or getter entry\n", stderr);
        FreeLibrary(image);
        return 3;
    }

    const unsigned short control = 0x007f;
    unsigned short previous;
    __asm fnstcw previous
    __asm fldcw control
    bool matched = true;
    std::puts("case\tgetter_mode\trequest\tmode\tflags\tactivation\tprimed\tstep\tcalls\tselector\tx87_exceptions\tresult");
    matched &= run_constructor(dll, vtable, 0x5a);
    matched &= run_constructor(dll, vtable, 0xa5);
    for (const auto& entry : cases) {
        matched &= run_case(entry, vtable, setter, false);
        matched &= run_case(entry, vtable, setter, true);
    }
    matched &= run_table_route(dll, vtable);
    __asm fldcw previous
    FreeLibrary(image);
    return matched ? 0 : 4;
}
