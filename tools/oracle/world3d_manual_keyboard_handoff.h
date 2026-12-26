// Stock m1.tbl, two MAN owners, and their shared action rows. Calls enter
// through EC80's vtable slot; its F100 call stays inside the GOG DLL.

using HandoffRequest = std::array<Word, 2>;
constexpr std::size_t handoff_steps = 9;
constexpr std::size_t handoff_words = 99;
constexpr std::size_t handoff_calls = 8;
using HandoffReply = std::array<Word, handoff_steps * handoff_words>;

struct HandoffHost {
    const void* const* methods;
    BYTE* owner;
    std::array<BYTE, 0x80> metadata{};
    std::array<std::array<Word, 7>, handoff_calls> calls{};
    Word count{};

    void note(Word action, Word row, Word value) {
        if (count < calls.size()) {
            calls[count] = {action, row, value, read<Word>(owner, 0x34),
                            read<Word>(owner, 0x38), owner[0x30], owner[0x31]};
        }
        ++count;
    }
};

static Word __stdcall handoff_read(HandoffHost* host, Word row, Word selector, void* out) {
    host->note(0, row, selector);
    if (selector != 0x64) return 0;
    write(out, 0, host->metadata.data());
    return 1;
}

static Word __stdcall handoff_set_mode(HandoffHost* host, Word row, Word mode) {
    host->note(1, row, mode);
    return 1;
}

static Word __stdcall handoff_tag(HandoffHost*, Word row) {
    return row < tags.size() ? tags[row] : row == tags.size() ? 1 : 0;
}

static Word __stdcall handoff_find(HandoffHost* host, Word start, Word wanted) {
    for (Word row = start; row <= tags.size(); ++row)
        if (handoff_tag(host, row) == wanted) return row;
    return 0xffff'ffff;
}

static Word __stdcall handoff_write_pose(HandoffHost* host, Word row, const void*) {
    host->note(2, row, 0);
    return 1;
}

static bool run_owner_handoff(BYTE* world, const HandoffRequest& request, HandoffReply& reply) {
    const auto scenario = request[0];
    const auto epoch = request[1];
    if (scenario > 2 || !epoch || epoch > 0xffff'fff0) return false;
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const auto update = reinterpret_cast<Update>(world + 0x10e90);
    const auto clear = reinterpret_cast<Clear>(world + 0x11200);

    const auto profile = profiles[1];
    BYTE* const iface_a = create(profile.man, profile.table, nullptr);
    BYTE* const iface_b = create(profile.man, profile.table, nullptr);
    if (!iface_a || !iface_b || iface_a == iface_b) return false;
    BYTE* const a = iface_a - 4;
    BYTE* const b = iface_b - 4;
    const BYTE* const vtable = read<const BYTE*>(a, 0);
    if (vtable != world + 0x20b14 || read<const BYTE*>(b, 0) != vtable ||
        read<const BYTE*>(vtable, 8) != world + 0xec80 ||
        read<const BYTE*>(vtable, 0x10) != world + 0xf100 ||
        read<const BYTE*>(vtable, 0x14) != world + 0xed20 ||
        read<const BYTE*>(vtable, 0x1c) != world + 0xf040 ||
        read<const BYTE*>(vtable, 0x20) != world + 0xf070) return false;
    const auto event = reinterpret_cast<OwnerEvent>(read<const BYTE*>(vtable, 8));
    const auto flags = reinterpret_cast<SetFlags>(read<const BYTE*>(vtable, 0x14));
    using GateControl = void (__stdcall*)(BYTE*, Word);
    const auto arm = reinterpret_cast<GateControl>(read<const BYTE*>(vtable, 0x1c));
    const auto close = reinterpret_cast<GateControl>(read<const BYTE*>(vtable, 0x20));

    std::array<const BYTE*, 3> keys_a{}, keys_b{};
    if (!stock_bindings(world, a, keys_a) || !stock_bindings(world, b, keys_b) ||
        keys_a != keys_b || read<Word>(a, 0x14) != 0 || read<Word>(b, 0x14) != 0) return false;
    const BYTE* const table = world + 0xa5948;
    const BYTE* const mouse = owner_table(world, 0, 1);
    const BYTE* const mouse_x = mouse + 4 + 4 * 0x88;
    const BYTE* const mouse_y = mouse_x + 0x88;
    const Word rmb = read<Word>(mouse_x, 0x5c);
    if (rmb >= 700 || read<Word>(mouse_y, 0x5c) != rmb ||
        read<Word>(mouse_x, 4) != 0x2a || read<Word>(mouse_y, 4) != 0x2a) return false;

    std::array<const void*, 16> methods{};
    methods[0x0c / 4] = reinterpret_cast<const void*>(&handoff_read);
    methods[0x18 / 4] = reinterpret_cast<const void*>(&handoff_set_mode);
    methods[0x1c / 4] = reinterpret_cast<const void*>(&handoff_tag);
    methods[0x24 / 4] = reinterpret_cast<const void*>(&handoff_find);
    methods[0x38 / 4] = reinterpret_cast<const void*>(&handoff_write_pose);
    HandoffHost host_a{methods.data(), a};
    HandoffHost host_b{methods.data(), b};

    const auto capture = [&](std::size_t step, HandoffHost* host) {
        Word* const start = reply.data() + step * handoff_words;
        Word* out = start;
        for (const BYTE* owner : {a,b}) {
            *out++ = read<Word>(owner, 0x18);
            *out++ = read<Word>(owner, 0x1c);
            *out++ = read<Word>(owner, 0x34);
            *out++ = read<Word>(owner, 0x38);
            *out++ = owner[0x30];
            *out++ = owner[0x31];
            *out++ = owner[0x32];
        }
        *out++ = read<Word>(table, 0x20);
        *out++ = read<Word>(table, 0x8884);
        *out++ = world[0x2a490 + 2];
        *out++ = world[0x2a490 + 4];
        *out++ = world[0x2a490 + 0x2a];
        *out++ = world[0x2a490 + rmb];
        for (const BYTE* row : {keys_a[0], keys_a[2], mouse_x, mouse_y}) {
            *out++ = read<Word>(row, 0x80);
            *out++ = read<Word>(row, 0x84);
        }
        const Word events = read<Word>(world, 0x795214);
        if (events > 4 || (host && host->count > handoff_calls)) return false;
        *out++ = events;
        std::memcpy(out, world + 0x13d5a8, events * 12);
        out += 4 * 3;
        if (host) {
            *out++ = host->count;
            for (Word index = 0; index < host->count; ++index) {
                for (Word value : host->calls[index]) *out++ = value;
            }
            host->count = 0;
        }
        return out <= start + handoff_words;
    };
    if (!capture(0, nullptr)) return false;
    for (HandoffHost* host : {&host_a, &host_b}) {
        if (host->owner[0x30] != 1 || host->owner[0x31] != 1 ||
            host->owner[0x32] != 1 || read<Word>(host->owner, 0x34) ||
            read<Word>(host->owner, 0x38)) return false;
        host->metadata[0x60] = 4;
        write(host->owner, 0x0c, host);
        flags(host->owner, weapon_rows[0], 3);
        if (host->count != 3 || host->calls[0][0] != 0 || host->calls[0][2] != 0x64 ||
            host->calls[1][0] != 1 || host->calls[1][2] != 0x21 ||
            host->calls[2][0] != 1 || host->calls[2][2] != 0 ||
            read<Word>(host->owner, 0x34) || read<Word>(host->owner, 0x38)) return false;
        host->count = 0;
    }
    write(a, 0x10, Word{0x11});
    write(b, 0x10, Word{0x22});
    close(b, 0);
    close(b, 1);
    arm(b, 0);
    arm(b, 1);
    if (!capture(1, nullptr)) return false;
    const auto key = [&](Word scan, bool down) {
        update(down ? WM_KEYDOWN : WM_KEYUP, 0, static_cast<LPARAM>(
            (scan << 16) | 1u | (down ? 0 : 0xc000'0000u)));
    };
    const auto send = [&](std::size_t step, HandoffHost& host, Word serial, Word time) {
        write(world, 0x7951a8, serial);
        write(world, 0x32a38, epoch + static_cast<Word>(step));
        event(host.owner, 1, time);
        return capture(step, &host);
    };

    clear();
    if (scenario == 0) {
        key(2, true);
    } else {
        if (scenario == 2) update(WM_RBUTTONDOWN, 0, 0);
        key(0x2a, true);
        if (scenario == 1) update(WM_RBUTTONDOWN, 0, 0);
    }
    if (!send(2, host_a, 1, 1)) return false;
    clear();
    if (scenario == 0) key(4, true);
    if (!send(3, host_b, scenario == 0 ? 1 : 3, 2)) return false;
    clear();
    if (!capture(4, nullptr) ||
        !send(5, host_b, scenario == 0 ? 2 : 4, 2) ||
        !send(6, host_b, scenario == 0 ? 2 : 4, 3)) return false;
    clear();
    key(2, false);
    key(2, true);
    if (!send(7, host_b, scenario == 0 ? 3 : 5, 4)) return false;
    clear();
    return send(8, host_b, scenario == 0 ? 4 : 6, 5);
}
