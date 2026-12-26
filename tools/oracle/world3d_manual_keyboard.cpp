// World3D.dll manual keyboard sequence oracle. Build with MSVC x86
// /std:c++20 /EHsc /O2 /W4 /WX /MT and winmm.lib. Run with the GOG
// directory as the working directory and the full World3D.dll path as argv[1].
//
// Binary stdin contains (profile, scenario) pairs of little-endian DWORDs.
// Each reply contains the game clock followed by ten 24-DWORD snapshots.
// Snapshots contain mask, three pending words, three stamps, four MAN flags,
// write count, and up to six (row, mode) pairs. Unused words are zero.
// --profiles loads all three managers into one image before the chosen replay.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;

template<class T> T read(const void* memory, std::size_t offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(memory) + offset, sizeof(value));
    return value;
}

template<class T> void write(void* memory, std::size_t offset, T value) {
    std::memcpy(static_cast<BYTE*>(memory) + offset, &value, sizeof(value));
}

struct Profile { const char* man; const char* table; };
constexpr std::array<Profile, 3> profiles{{
    {"hero.man", "hero.tbl"}, {"table_1.man", "m1.tbl"}, {"table_2.man", "m2.tbl"},
}};
constexpr std::array<Word, 4> weapon_rows{0, 2, 4, 6};
constexpr std::array<Word, 9> tags{2, 24, 2, 18, 2, 24, 2, 24, 24};
constexpr std::size_t snapshot_words = 24;
constexpr std::size_t snapshot_count = 10;
using Reply = std::array<Word, 1 + snapshot_count * snapshot_words>;
constexpr Word initial_epoch = 0x1234'5678;
constexpr Word next_tick_epoch = 0x3344'5566;
constexpr Word callback_epoch = 0x5566'7788;

struct Host {
    const void* const* vtable;
    std::array<std::array<Word, 2>, 24> writes{};
    Word count{};
    BYTE* world{};
    bool change_clock{};
};

// Control callbacks used by the original World3D manager.
static Word __stdcall read_value(Host*, Word, Word, void*) { return 0; }

static Word __stdcall tag(Host*, Word row) {
    return row < tags.size() ? tags[row] : 0;
}

static Word __stdcall find(Host*, Word start, Word wanted) {
    for (Word row = start; row < tags.size(); ++row)
        if (tags[row] == wanted) return row;
    return 0xffff'ffff;
}

static Word __stdcall set_state(Host* host, Word row, Word mode) {
    if (host->count < host->writes.size()) host->writes[host->count] = {row, mode};
    ++host->count;
    if (host->change_clock) write(host->world, 0x32a38, callback_epoch);
    return 1;
}

using Create = BYTE* (__stdcall*)(const char*, const char*, void*);
using SetFlags = void (__stdcall*)(void*, Word, Word);
using ReadFlags = Word (__stdcall*)(void*, Word);
using Dispatch = void (__stdcall*)(void*, void*);
using Tick = void (__stdcall*)(void*);
using Update = void (__stdcall*)(UINT, WPARAM, LPARAM);
using Clear = void (__stdcall*)();

static bool stock_bindings(BYTE* world, BYTE* manager, std::array<const BYTE*, 3>& actions) {
    const auto id = read<int>(manager, 0x14);
    if (id < 0) return false;
    constexpr std::size_t keyboard_base = 0xa596c;
    constexpr std::size_t profile_stride = 0xc7a4;
    constexpr std::size_t keyboard_capacity = 128;
    const std::size_t keyboard = keyboard_base + static_cast<std::size_t>(id) * profile_stride;
    const Word count = read<Word>(world, keyboard);
    if (count > keyboard_capacity) return false;
    for (Word i = 0; i < count; ++i) {
        const BYTE* binding = world + keyboard + 4 + i * 0x88;
        if (read<Word>(binding, 0x64) != 2 || read<Word>(binding, 0x68) != 13) continue;
        const Word ordinal = read<Word>(binding, 0x70);
        if (ordinal < 1 || ordinal > actions.size()) continue;
        // These are the authored conditions used by the Rust replay.
        const Word required = read<Word>(binding, 0x04);
        const Word excluded_count = read<Word>(binding, 0x58);
        const Word scan = read<Word>(binding, 0x5c);
        const Word state = read<Word>(binding, 0x60);
        const Word mode = read<Word>(binding, 0x74);
        if (actions[ordinal - 1] || required || excluded_count || scan != ordinal + 1 ||
            state != 1 || mode) {
            std::fprintf(stderr, "binding %u ordinal %u: +04=%x +58=%x +5c=%x +60=%x +74=%x\n",
                         i, ordinal, required, excluded_count, scan, state, mode);
            return false;
        }
        actions[ordinal - 1] = binding;
    }
    for (const BYTE* action : actions) if (!action) return false;
    return true;
}

static bool run(BYTE* world, Word profile, Word scenario, bool shared_profiles, Reply& reply) {
    if (profile >= profiles.size() || scenario > 3) return false;
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const auto set_flags = reinterpret_cast<SetFlags>(world + 0xed20);
    const auto flags = reinterpret_cast<ReadFlags>(world + 0xf000);
    const auto dispatch = reinterpret_cast<Dispatch>(world + 0xfb40);
    const auto update = reinterpret_cast<Update>(world + 0x10e90);
    const auto tick = reinterpret_cast<Tick>(world + 0xf100);
    const auto clear = reinterpret_cast<Clear>(world + 0x11200);
    BYTE* manager = nullptr;
    std::array<std::array<const BYTE*, 3>, profiles.size()> profile_actions{};
    for (Word index = 0; index < profiles.size(); ++index) {
        if (!shared_profiles && index != profile) continue;
        BYTE* iface = create(profiles[index].man, profiles[index].table, nullptr);
        if (!iface) return false;
        BYTE* const owner = iface - 4;
        if (read<const BYTE*>(owner, 0) != world + 0x20b14 ||
            read<Word>(owner, 0x14) != (shared_profiles ? index : 0) ||
            !stock_bindings(world, owner, profile_actions[index])) return false;
        if (index == profile) manager = owner;
    }

    std::array<const void*, 16> methods{};
    methods[0x0c / 4] = reinterpret_cast<const void*>(&read_value);
    methods[0x18 / 4] = reinterpret_cast<const void*>(&set_state);
    methods[0x1c / 4] = reinterpret_cast<const void*>(&tag);
    methods[0x24 / 4] = reinterpret_cast<const void*>(&find);
    Host host{methods.data()};
    host.world = world;
    write(manager, 0x0c, &host);
    // B270 initializes both MAN countdowns to zero. The Control getter used by
    // ED20 deliberately misses selector 0x64 in this replay.
    if (read<Word>(manager, 0x34) || read<Word>(manager, 0x38)) return false;
    for (Word row : weapon_rows) set_flags(manager, row, 3);
    for (Word ordinal : {2u, 4u}) {
        std::array<BYTE, 0x84> action{};
        write(action.data(), 0, Word{1});
        write(action.data(), 0x64, Word{2});
        write(action.data(), 0x68, Word{13});
        write(action.data(), 0x70, ordinal);
        write(action.data(), 0x80, Word{1});
        dispatch(manager, action.data());
    }
    if (host.count > host.writes.size()) return false;
    host.count = 0;

    const auto& actions = profile_actions[profile];

    // A nonzero clock makes the +0x84 stores observable.
    write(world, 0x32a38, initial_epoch);
    reply[0] = read<Word>(world, 0x32a38);

    const auto snapshot = [&](std::size_t index) {
        if (index >= snapshot_count || host.count > 6 ||
            read<Word>(manager, 0x34) || read<Word>(manager, 0x38)) return false;
        for (Word other = 0; other < profiles.size(); ++other) {
            if (other == profile) continue;
            for (const BYTE* action : profile_actions[other]) {
                if (action && (read<Word>(action, 0x80) || read<Word>(action, 0x84))) return false;
            }
        }
        Word* out = reply.data() + 1 + index * snapshot_words;
        for (std::size_t i = 0; i < weapon_rows.size(); ++i) {
            const Word row = weapon_rows[i];
            if (manager[0x5a + 4 * row]) out[0] |= 1u << i;
            out[7 + i] = flags(manager, row);
        }
        for (std::size_t i = 0; i < actions.size(); ++i) {
            out[1 + i] = read<Word>(actions[i], 0x80);
            out[4 + i] = read<Word>(actions[i], 0x84);
        }
        out[11] = host.count;
        for (Word i = 0; i < host.count; ++i) {
            out[12 + 2 * i] = host.writes[i][0];
            out[13 + 2 * i] = host.writes[i][1];
        }
        host.count = 0;
        return true;
    };
    const auto edge = [&](Word digit, bool down) {
        const Word scan = digit + 1;
        const Word data = (scan << 16) | 1u | (down ? 0u : 0xc000'0000u);
        update(down ? WM_KEYDOWN : WM_KEYUP, '0' + digit, static_cast<LPARAM>(data));
    };
    std::size_t index = 0;
    const auto frame = [&]() {
        if (index >= snapshot_count) return false;
        tick(manager);
        clear();
        return snapshot(index++);
    };
    clear();
    if (!snapshot(index++)) return false;
    if (scenario == 3) {
        edge(1u, true);
        if (!frame()) return false;
        write(world, 0x32a38, next_tick_epoch);
        edge(3u, true);
        host.change_clock = true;
        if (!frame()) return false;
        host.change_clock = false;
        return frame();
    }
    if (scenario == 0) {
        for (Word digit : {1u, 3u, 2u}) {
            edge(digit, true);
            if (!frame() || !frame()) return false;
            edge(digit, false);
            if (!frame()) return false;
        }
    } else {
        for (Word digit : {1u, 3u, 2u}) {
            edge(digit, true);
            if (scenario == 2) edge(digit, false);
        }
        if (!frame() || !frame()) return false;
    }
    return true;
}

// --events uses four operations and snapshots the complete keyboard table.
// Each operation is (kind, WPARAM, LPARAM), where 0 is down, 1 is up and
// 2 invokes the unconditional prefix of 0x11200. Unused queue words in
// replies are zero. The native queue tail is filled with a separate canary.
constexpr std::size_t event_slots = 101;
constexpr std::size_t event_steps = 4;
constexpr std::size_t key_bytes = 700;
constexpr std::size_t event_state_bytes = 16 + key_bytes + event_slots * 12;
constexpr std::size_t event_request_bytes = event_state_bytes + event_steps * 12;
using KeyTable = std::array<BYTE, key_bytes>;
using EventQueue = std::array<std::array<Word, 3>, event_slots>;
using EventReply = std::array<BYTE, event_state_bytes * event_steps>;

struct EventState {
    Word enabled, active, mouse, count;
    KeyTable keys;
    EventQueue queue;
};

static EventState read_event_state(const BYTE* world) {
    EventState state{};
    state.enabled = read<Word>(world, 0x234fc);
    state.active = read<Word>(world, 0x23500);
    state.mouse = read<Word>(world, 0x79520c);
    state.count = read<Word>(world, 0x795214);
    std::memcpy(state.keys.data(), world + 0x2a490, state.keys.size());
    std::memcpy(state.queue.data(), world + 0x13d5a8, sizeof(state.queue));
    return state;
}

static void write_event_snapshot(BYTE* out, const EventState& state) {
    write(out, 0, state.enabled);
    write(out, 4, state.active);
    write(out, 8, state.mouse);
    write(out, 12, state.count);
    std::memcpy(out + 16, state.keys.data(), state.keys.size());
    std::memcpy(out + 16 + key_bytes, state.queue.data(), state.count * 12);
}

static bool check_key_operation(const EventState& before, const EventState& after,
                                Word kind, Word parameter) {
    if (after.enabled != before.enabled || after.active != before.active ||
        after.mouse != before.mouse) return false;
    KeyTable keys = before.keys;
    EventQueue queue = before.queue;
    if (after.count != before.count) {
        if (before.count >= 100 || after.count != before.count + 1) return false;
        const Word scan = (parameter >> 16) & 0x1ff;
        const Word down = kind == 0 ? 1u : 0u;
        keys[scan] = static_cast<BYTE>(down);
        queue[before.count] = {down, scan, 0};
    }
    // Includes unchanged keys and every unmodified or absent queue record.
    return after.keys == keys && after.queue == queue;
}

static bool run_events(BYTE* world, const std::array<BYTE, event_request_bytes>& request,
                       EventReply& reply) {
    const Word count = read<Word>(request.data(), 12);
    if (count > event_slots) return false;
    write(world, 0x234fc, read<Word>(request.data(), 0));
    write(world, 0x23500, read<Word>(request.data(), 4));
    write(world, 0x79520c, read<Word>(request.data(), 8));
    write(world, 0x795214, count);
    // Keep the joystick path of 0x11200 outside this keyboard-only fixture.
    write(world, 0x79522c, Word{0});
    std::memcpy(world + 0x2a490, request.data() + 16, key_bytes);
    for (std::size_t i = 0; i < event_slots; ++i) {
        std::array<Word, 3> row{};
        if (i < count) {
            std::memcpy(row.data(), request.data() + 16 + key_bytes + 12 * i, 12);
        } else {
            for (std::size_t j = 0; j < row.size(); ++j)
                row[j] = 0xa519'0000u ^ static_cast<Word>(3 * i + j);
        }
        std::memcpy(world + 0x13d5a8 + 12 * i, row.data(), 12);
    }
    const auto update = reinterpret_cast<Update>(world + 0x10e90);
    const auto clear = reinterpret_cast<Clear>(world + 0x11200);
    for (std::size_t step = 0; step < event_steps; ++step) {
        const std::size_t offset = event_state_bytes + 12 * step;
        const Word kind = read<Word>(request.data(), offset);
        const Word wparam = read<Word>(request.data(), offset + 4);
        const Word lparam = read<Word>(request.data(), offset + 8);
        const EventState before = read_event_state(world);
        if (kind == 2) {
            clear();
        } else if (kind < 2) {
            update(kind == 0 ? WM_KEYDOWN : WM_KEYUP, static_cast<WPARAM>(wparam),
                   static_cast<LPARAM>(lparam));
        } else {
            return false;
        }
        const EventState after = read_event_state(world);
        if (after.count > event_slots) return false;
        if (kind == 2) {
            if (after.enabled != before.enabled || after.active != before.active ||
                after.mouse != 0 || after.count != 0 || after.keys != before.keys ||
                after.queue != before.queue) return false;
        } else if (!check_key_operation(before, after, kind, lparam)) {
            return false;
        }
        write_event_snapshot(reply.data() + step * event_state_bytes, after);
    }
    return true;
}

// --owner exercises 0xec80 and 0xeb70 on three stock MAN profiles. Stock
// joystick tables are empty, so four controlled rows are added for that pass.
constexpr std::array<Word, 3> owner_keyboard_counts{26, 31, 35};
constexpr std::array<std::size_t, 3> owner_table_base{0xa596c, 0xa9d70, 0xabf74};
constexpr std::size_t owner_profile_stride = 0xc7a4;
constexpr std::size_t owner_rows = 128;
constexpr std::size_t owner_scalars = 17;
constexpr std::size_t owner_snapshot_words = owner_scalars + 70 + 2 * owner_rows;
constexpr std::size_t owner_step_words = owner_snapshot_words;
constexpr std::size_t owner_steps = 4;
constexpr std::size_t owner_request_words = 19 + 11 * owner_steps;
using OwnerRequest = std::array<Word, owner_request_words>;
using OwnerReply = std::array<Word, owner_snapshot_words + owner_steps * owner_step_words>;
using OwnerEvent = void (__fastcall*)(BYTE*, Word, Word);
using OwnerReset = void (__stdcall*)(BYTE*);

static Word owner_count(Word profile, std::size_t device) {
    return device == 0 ? owner_keyboard_counts[profile] : device == 1 ? 8u : 4u;
}

static BYTE* owner_table(BYTE* world, Word profile, std::size_t device) {
    return world + owner_table_base[device] + profile * owner_profile_stride;
}

struct OwnerFixture {
    BYTE* world;
    BYTE* owner;

    void scalars(Word* out) const {
        out[0] = read<Word>(owner, 0x14);
        out[1] = read<Word>(owner, 0x18);
        out[2] = read<Word>(owner, 0x1c);
        out[3] = read<Word>(world, 0x7951a8);
        out[4] = read<BYTE>(owner, 0x30);
        out[5] = read<BYTE>(owner, 0x31);
        out[6] = read<BYTE>(owner, 0x32);
        out[7] = read<Word>(owner, 0x34);
        out[8] = read<Word>(owner, 0x38);
        out[9] = read<Word>(owner, 0x20);
        out[10] = read<Word>(owner, 0x24);
        out[11] = read<std::uint16_t>(owner, 0x28);
        out[12] = read<Word>(owner, 0x2c);
        out[13] = read<BYTE>(owner, 0x3c);
        for (std::size_t i = 0; i < 3; ++i) out[14 + i] = read<Word>(world, 0x79523c + 4 * i);
    }

    void snapshot(Word* out) const {
        scalars(out);
        for (std::size_t row = 0; row < 70; ++row)
            out[owner_scalars + row] = read<Word>(owner, 0x58 + 4 * row);
        std::size_t pos = owner_scalars + 70;
        for (Word profile = 0; profile < 3; ++profile) {
            for (std::size_t device = 0; device < 3; ++device) {
                BYTE* table = owner_table(world, profile, device);
                for (Word row = 0; row < owner_count(profile, device); ++row) {
                    const BYTE* binding = table + 4 + row * 0x88;
                    out[pos++] = read<Word>(binding, 0x80);
                    out[pos++] = read<Word>(binding, 0x84);
                }
            }
        }
        if (pos != owner_snapshot_words) std::abort();
    }

};

static bool run_owner(BYTE* world, const OwnerRequest& request, OwnerReply& reply) {
    if (request[0] >= 3) return false;
    const auto valid_profile = [](Word id) { return id < 3 || id == 0xffff'ffffu; };
    if (!valid_profile(request[1]) || request[5] > 255 || request[6] > 255 ||
        request[7] > 255 || request[12] > 0xffff || request[14] > 255) return false;
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    std::array<BYTE*, 3> owners{};
    for (Word i = 0; i < 3; ++i) {
        BYTE* iface = create(profiles[i].man, profiles[i].table, nullptr);
        if (!iface) return false;
        owners[i] = iface - 4;
        const BYTE* vtable = read<const BYTE*>(owners[i], 0);
        if (vtable != world + 0x20b14 || read<const BYTE*>(vtable, 8) != world + 0xec80 ||
            read<const BYTE*>(vtable, 0x10) != world + 0xf100 ||
            read<Word>(owners[i], 0x14) != i) return false;
        for (std::size_t device = 0; device < 3; ++device) {
            BYTE* table = owner_table(world, i, device);
            const Word expected = device == 0 ? owner_keyboard_counts[i] : device == 1 ? 8u : 0u;
            if (read<Word>(table, 0) != expected) return false;
            if (device == 2) write(table, 0, Word{4});
        }
    }
    BYTE* owner = owners[request[0]];
    if (request[1] != 0xffff'ffffu && request[7] != 0) return false;
    const auto event = reinterpret_cast<OwnerEvent>(world + 0xec80);
    const auto reset = reinterpret_cast<OwnerReset>(world + 0xeb70);
    write(owner, 0x14, request[1]);
    write(owner, 0x18, request[2]);
    write(owner, 0x1c, request[3]);
    write(world, 0x7951a8, request[4]);
    for (std::size_t i = 0; i < 3; ++i) write(owner, 0x30 + i, static_cast<BYTE>(request[5 + i]));
    write(owner, 0x34, request[8]);
    write(owner, 0x38, request[9]);
    write(owner, 0x20, request[10]);
    write(owner, 0x24, request[11]);
    write(owner, 0x28, static_cast<std::uint16_t>(request[12]));
    write(owner, 0x2c, request[13]);
    write(owner, 0x3c, static_cast<BYTE>(request[14]));
    for (std::size_t i = 0; i < 3; ++i) write(world, 0x79523c + 4 * i, request[15 + i]);
    const Word seed = request[18];
    for (Word row = 0; row < 70; ++row) write(owner, 0x58 + 4 * row, seed ^ (0x0101'0101u * (row + 1)));
    Word ordinal = 0;
    for (Word profile = 0; profile < 3; ++profile) {
        for (std::size_t device = 0; device < 3; ++device) {
            BYTE* table = owner_table(world, profile, device);
            for (Word row = 0; row < owner_count(profile, device); ++row, ++ordinal) {
                BYTE* binding = table + 4 + row * 0x88;
                const Word pattern = (seed + 5 * ordinal) & 7;
                const Word pending = pattern < 2 ? 1u : pattern == 2 ? 2u : pattern == 3 ? 0xffff'ffffu : 0u;
                write(binding, 0x80, pending);
                write(binding, 0x84, seed ^ (0x9e37'79b9u * (ordinal + 1)));
            }
        }
    }
    if (ordinal != owner_rows) return false;
    OwnerFixture fixture{world, owner};
    fixture.snapshot(reply.data());
    for (std::size_t i = 0; i < owner_steps; ++i) {
        const Word* op = request.data() + 19 + 11 * i;
        if (!valid_profile(op[5]) || op[3] != 0) return false;
        write(world, 0x7951a8, op[2]);
        if (op[0] == 0xffff'ffffu) {
            reset(owner);
        } else {
            if (op[0] == 4) {
                // This isolated B300 branch writes only the MAN rows.
                if (op[1] != 1 || static_cast<int>(read<Word>(owner, 0x14)) >= 0) return false;
            }
            event(owner, op[0], op[1]);
        }
        fixture.snapshot(reply.data() + owner_snapshot_words + i * owner_step_words);
    }
    return true;
}

// --owner-gates exercises the two MAN gate slots on owners sharing one TBL.
// Request: profile, token A, token B, seed, initial gate A, initial gate B.
// Reply: four EAX words (self normalized to one), then five snapshots. Each
// snapshot holds both owners' five mutable cells, three cached profile tokens,
// three shared words, and pending/stamp for every row of the three profiles.
using Gate = Word (__stdcall*)(BYTE*);
using GateRequest = std::array<Word, 6>;
constexpr std::size_t gate_snapshot_words = 16 + 2 * owner_rows;
using GateReply = std::array<Word, 4 + 5 * gate_snapshot_words>;

static void seed_gate_poses(BYTE* owner, Word seed, BYTE gate) {
    write(owner, 0x20, seed ^ 0x1234'5678u);
    write(owner, 0x24, seed ^ 0xaabb'ccddu);
    write(owner, 0x28, static_cast<std::uint16_t>(seed ^ 0xab10u));
    write(owner, 0x2c, seed ^ 0x6789'1011u);
    write(owner, 0x32, gate);
}

static bool call_gate(BYTE* owner, Gate call, bool enable, Word& eax) {
    std::array<BYTE, 0x170> expected{};
    std::memcpy(expected.data(), owner, expected.size());
    write(expected.data(), 0x32, static_cast<BYTE>(enable));
    if (enable) {
        write(expected.data(), 0x20, Word{0});
        write(expected.data(), 0x24, Word{0});
        write(expected.data(), 0x28, std::uint16_t{0});
        write(expected.data(), 0x2c, Word{0});
    }
    eax = call(owner);
    if (!enable) {
        if (eax != reinterpret_cast<Word>(owner)) return false;
        eax = 1;
    }
    return std::memcmp(owner, expected.data(), expected.size()) == 0;
}

static bool run_owner_gates(BYTE* world, const GateRequest& request, GateReply& reply) {
    const Word profile = request[0];
    if (profile >= profiles.size() || request[4] > 255 || request[5] > 255) return false;
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const BYTE* const vtable = world + 0x20b14;
    const auto disable = reinterpret_cast<Gate>(read<const BYTE*>(vtable, 0x24));
    const auto enable = reinterpret_cast<Gate>(read<const BYTE*>(vtable, 0x28));
    if (reinterpret_cast<const BYTE*>(disable) != world + 0xf0a0 ||
        reinterpret_cast<const BYTE*>(enable) != world + 0xf0b0) return false;
    const auto make_owner = [&](Word id) -> BYTE* {
        BYTE* iface = create(profiles[id].man, profiles[id].table, nullptr);
        if (!iface) return nullptr;
        BYTE* owner = iface - 4;
        return read<const BYTE*>(owner, 0) == vtable && read<Word>(owner, 0x14) == id ? owner : nullptr;
    };
    BYTE* first = nullptr;
    for (Word id = 0; id < profiles.size(); ++id) {
        BYTE* owner = make_owner(id);
        if (!owner) return false;
        if (id == profile) first = owner;
        BYTE* joy = owner_table(world, id, 2);
        if (read<Word>(joy, 0) != 0) return false;
        write(joy, 0, Word{4});
    }
    BYTE* second = make_owner(profile);
    if (!first || !second || first == second) return false;
    std::array<const BYTE*, 3> keys_a{}, keys_b{};
    if (!stock_bindings(world, first, keys_a) || !stock_bindings(world, second, keys_b) || keys_a != keys_b)
        return false;
    write(first, 0x10, request[1]);
    write(second, 0x10, request[2]);
    const Word seed = request[3];
    seed_gate_poses(first, seed, static_cast<BYTE>(request[4]));
    seed_gate_poses(second, ~seed, static_cast<BYTE>(request[5]));
    Word ordinal = 0;
    for (Word id = 0; id < profiles.size(); ++id) {
        write(world, 0xa5968 + id * owner_profile_stride, seed ^ (0x25b7'0000u + id));
        write(world, 0x79523c + 4 * id, seed + id + 1);
        for (std::size_t device = 0; device < 3; ++device) {
            BYTE* table = owner_table(world, id, device);
            if (read<Word>(table, 0) != owner_count(id, device)) return false;
            for (Word row = 0; row < owner_count(id, device); ++row, ++ordinal) {
                BYTE* binding = table + 4 + 0x88 * row;
                const Word raw = (seed + ordinal) & 3;
                write(binding, 0x80, raw == 3 ? 0xffff'ffffu : raw);
                write(binding, 0x84, seed ^ (0x9e37'79b9u * (ordinal + 1)));
            }
        }
    }
    if (ordinal != owner_rows) return false;
    const auto snapshot = [&](std::size_t step) {
        Word* out = reply.data() + 4 + step * gate_snapshot_words;
        for (const BYTE* owner : {first, second}) {
            *out++ = read<BYTE>(owner, 0x32);
            *out++ = read<Word>(owner, 0x20);
            *out++ = read<Word>(owner, 0x24);
            *out++ = read<std::uint16_t>(owner, 0x28);
            *out++ = read<Word>(owner, 0x2c);
        }
        for (Word id = 0; id < profiles.size(); ++id)
            *out++ = read<Word>(world, 0xa5968 + id * owner_profile_stride);
        for (Word i = 0; i < 3; ++i) *out++ = read<Word>(world, 0x79523c + 4 * i);
        for (Word id = 0; id < profiles.size(); ++id) {
            for (std::size_t device = 0; device < 3; ++device) {
                const BYTE* table = owner_table(world, id, device);
                for (Word row = 0; row < owner_count(id, device); ++row) {
                    const BYTE* binding = table + 4 + 0x88 * row;
                    *out++ = read<Word>(binding, 0x80);
                    *out++ = read<Word>(binding, 0x84);
                }
            }
        }
    };
    snapshot(0);
    if (!call_gate(first, disable, false, reply[0])) return false;
    snapshot(1);
    if (!call_gate(first, enable, true, reply[1])) return false;
    snapshot(2);
    // A new pending edge is in the same physical record for both managers.
    BYTE* shared_binding = const_cast<BYTE*>(keys_a[0]);
    write(shared_binding, 0x80, Word{1});
    write(shared_binding, 0x84, seed ^ 0x02d1'03a9u);
    if (!call_gate(second, disable, false, reply[2])) return false;
    snapshot(3);
    if (!call_gate(second, enable, true, reply[3])) return false;
    snapshot(4);
    return true;
}

#include "world3d_manual_keyboard_handoff.h"

int wmain(int argc, wchar_t** argv) {
    const bool events = argc == 3 && std::wcscmp(argv[2], L"--events") == 0;
    const bool shared_profiles = argc == 3 && std::wcscmp(argv[2], L"--profiles") == 0;
    const bool owner = argc == 3 && std::wcscmp(argv[2], L"--owner") == 0;
    const bool gates = argc == 3 && std::wcscmp(argv[2], L"--owner-gates") == 0;
    const bool handoff = argc == 3 && std::wcscmp(argv[2], L"--owner-handoff") == 0;
    if (argc != 2 && !events && !shared_profiles && !owner && !gates && !handoff) return 1;
    constexpr std::array<BYTE, 32> sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 208896, sha, absolute);
    if (!file) return 2;
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) {
        CloseHandle(file);
        return 3;
    }
    std::array<BYTE, event_request_bytes> request{};
    const std::size_t request_size = events ? event_request_bytes :
        owner ? sizeof(OwnerRequest) : gates ? sizeof(GateRequest) : 2 * sizeof(Word);
    for (;;) {
        const std::size_t count = std::fread(request.data(), 1, request_size, stdin);
        if (!count && std::feof(stdin)) break;
        if (count != request_size) { CloseHandle(file); return 4; }
        // Reload the image for each independent case to reset its globals.
        const HMODULE library = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
        if (!library) { CloseHandle(file); return 5; }
        bool ok;
        if (handoff) {
            HandoffRequest handoff_request{};
            std::memcpy(handoff_request.data(), request.data(), sizeof(handoff_request));
            HandoffReply reply{};
            ok = run_owner_handoff(reinterpret_cast<BYTE*>(library), handoff_request, reply);
            if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
        } else if (gates) {
            GateRequest gate_request{};
            std::memcpy(gate_request.data(), request.data(), sizeof(gate_request));
            GateReply reply{};
            ok = run_owner_gates(reinterpret_cast<BYTE*>(library), gate_request, reply);
            if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
        } else if (owner) {
            OwnerRequest owner_request{};
            std::memcpy(owner_request.data(), request.data(), sizeof(owner_request));
            OwnerReply reply{};
            ok = run_owner(reinterpret_cast<BYTE*>(library), owner_request, reply);
            if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
        } else if (events) {
            EventReply reply{};
            ok = run_events(reinterpret_cast<BYTE*>(library), request, reply);
            if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
        } else {
            Reply reply{};
            ok = run(reinterpret_cast<BYTE*>(library), read<Word>(request.data(), 0),
                     read<Word>(request.data(), 4), shared_profiles, reply);
            if (ok) ok = std::fwrite(reply.data(), 1, sizeof(reply), stdout) == sizeof(reply);
        }
        FreeLibrary(library);
        if (!ok) {
            CloseHandle(file);
            return 6;
        }
    }
    CloseHandle(file);
    return std::fflush(stdout) ? 7 : 0;
}
