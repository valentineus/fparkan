// World3D.dll 0xf2c3..0xf8d4 through two genuine MAN owners.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/world3d_manual_profile_rows.obj tools/oracle/world3d_manual_profile_dispatch.cpp /link /OUT:target/oracle/world3d_manual_profile_rows.exe winmm.lib
// Run in the GOG directory with the absolute World3D.dll path as argv[1].
// A class-2 command-13 FB40 reads the controlled Control host once. The host
// records the physical row via its authored ordinal and may change live cells.
#define wmain keyboard_replay_main
#include "world3d_manual_keyboard.cpp"
#undef wmain

constexpr std::size_t dispatch_profile_words = 0xc7a4 / 4;
constexpr std::size_t dispatch_rows = 4;
constexpr std::size_t dispatch_events = 4;
constexpr std::size_t dispatch_calls = 64;
constexpr std::array<std::size_t, 3> dispatch_counts{0x24, 0x4428, 0x662c};
constexpr std::array<Word, 3> dispatch_capacity{128, 64, 64};

struct DispatchStep {
    Word mouse, joy, epoch, count;
    std::array<std::array<Word, 3>, dispatch_events> events;
    // 0 none, 1 epoch, 2 row active, 3 device count, 4 event count,
    // 5 mouse gate, 6 joystick gate, 7 modifier state.
    Word mutation, target, value;
};
struct DispatchRequest {
    std::array<Word, dispatch_profile_words> profile;
    std::array<DispatchStep, 2> steps;
};
struct DispatchReplyStep {
    std::array<Word, dispatch_profile_words> profile;
    Word mouse, joy, epoch, count;
    std::array<std::array<Word, 3>, dispatch_events> events;
    Word calls;
    std::array<std::array<Word, 4>, dispatch_calls> trace;
};
using DispatchReply = std::array<DispatchReplyStep, 2>;
static_assert(sizeof(DispatchStep) == 19 * sizeof(Word));
static_assert(sizeof(DispatchRequest) == (dispatch_profile_words + 38) * sizeof(Word));
static_assert(sizeof(DispatchReplyStep) == (dispatch_profile_words + 273) * sizeof(Word));

static BYTE* dispatch_row(BYTE* profile, Word ordinal) {
    if (ordinal >= 3 * dispatch_rows) return nullptr;
    const auto device = ordinal / dispatch_rows;
    const auto index = ordinal % dispatch_rows;
    return profile + dispatch_counts[device] + 4 + index * 0x88;
}

struct DispatchHost {
    const void* const* methods;
    BYTE* world;
    BYTE* profile;
    const DispatchStep* step;
    DispatchReplyStep* reply;
    bool valid;
};

static Word __stdcall dispatch_find(DispatchHost*, Word start, Word wanted) {
    return wanted == 2 && start < 3 * dispatch_rows ? start : 0xffff'ffffu;
}

static Word __stdcall dispatch_read(DispatchHost* host, Word row, Word selector, void*) {
    if (selector != 1 || row >= 3 * dispatch_rows || host->reply->calls >= dispatch_calls) {
        host->valid = false;
        return 0;
    }
    BYTE* const binding = dispatch_row(host->profile, row);
    const Word index = host->reply->calls++;
    host->reply->trace[index] = {
        row, read<Word>(host->world, 0x32a38), read<Word>(binding, 0x80),
        read<Word>(binding, 0x84),
    };
    if (index == 0) {
        const auto& step = *host->step;
        switch (step.mutation) {
        case 0: break;
        case 1: write(host->world, 0x32a38, step.value); break;
        case 2:
            if (auto* target = dispatch_row(host->profile, step.target))
                write(target, 0x80, step.value);
            else host->valid = false;
            break;
        case 3:
            if (step.target < 3 && step.value <= dispatch_rows)
                write(host->profile, dispatch_counts[step.target], step.value);
            else host->valid = false;
            break;
        case 4:
            if (step.value <= dispatch_events) write(host->world, 0x795214, step.value);
            else host->valid = false;
            break;
        case 5: write(host->world, 0x79520c, step.value); break;
        case 6: write(host->world, 0x795210, step.value); break;
        case 7:
            if (step.target < 2) write(host->profile, 0x8884 + 4 * step.target, step.value);
            else host->valid = false;
            break;
        default: host->valid = false;
        }
    }
    // The native FB40 uses the zero result and performs its ordinary cleanup.
    return 0;
}

static bool run_dispatch(BYTE* world, const DispatchRequest& request, DispatchReply& reply) {
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    BYTE* const first = create("table_1.man", "m1.tbl", nullptr);
    BYTE* const second = create("table_1.man", "m1.tbl", nullptr);
    if (!first || !second || first == second) return false;
    const std::array<BYTE*, 2> owners{first - 4, second - 4};
    const BYTE* const vtable = read<const BYTE*>(owners[0], 0);
    if (vtable != world + 0x20b14 || read<const BYTE*>(owners[1], 0) != vtable ||
        read<const BYTE*>(vtable, 8) != world + 0xec80 ||
        read<const BYTE*>(vtable, 0x10) != world + 0xf100 ||
        read<Word>(owners[0], 0x14) || read<Word>(owners[1], 0x14)) return false;
    const auto event = reinterpret_cast<OwnerEvent>(read<const BYTE*>(vtable, 8));
    BYTE* const profile = world + 0xa5948;
    std::memcpy(profile, request.profile.data(), sizeof(request.profile));
    if (read<Word>(profile, 0x8830) > 2) return false;
    for (Word device = 0; device < 3; ++device) {
        if (read<Word>(profile, dispatch_counts[device]) > dispatch_rows) return false;
        for (Word index = 0; index < dispatch_rows; ++index) {
            const Word ordinal = device * dispatch_rows + index;
            BYTE* const row = dispatch_row(profile, ordinal);
            if (read<Word>(row, 0x64) != 2 || read<Word>(row, 0x68) != 13 ||
                read<Word>(row, 0x70) != ordinal + 1 || read<Word>(row, 0x7c) != 0 ||
                read<Word>(row, 0x58) > 20) return false;
        }
    }
    for (Word i = 0; i < read<Word>(profile, 0x8830); ++i)
        if (read<Word>(profile, 0xc754 + 4 * i) != 0) return false;

    std::array<const void*, 16> methods{};
    methods[0x0c / 4] = reinterpret_cast<const void*>(&dispatch_read);
    methods[0x24 / 4] = reinterpret_cast<const void*>(&dispatch_find);
    DispatchHost host{methods.data(), world, profile, nullptr, nullptr, true};
    for (std::size_t i = 0; i < owners.size(); ++i) {
        BYTE* const owner = owners[i];
        write(owner, 0x0c, &host);
        write(owner, 0x10, i == 0 ? Word{0x101} : Word{0x202});
        write(owner, 0x18, Word{0});
        write(owner, 0x1c, Word{1});
        write(owner, 0x30, BYTE{0}); // Skip the unrelated mouse cadence prefix.
        write(owner, 0x31, BYTE{1});
        write(owner, 0x32, BYTE{1});
        write(owner, 0x34, Word{0});
        write(owner, 0x38, Word{0});
        write(owner, 0x3d, BYTE{0});
        write(owner, 0x3e, BYTE{0});
    }
    write(world, 0x23500, Word{0});
    write(world, 0x7951a8, Word{1});
    for (std::size_t i = 0; i < owners.size(); ++i) {
        const auto& step = request.steps[i];
        auto& out = reply[i];
        if (step.count > dispatch_events || step.mutation > 7) return false;
        write(world, 0x79520c, step.mouse);
        write(world, 0x795210, step.joy);
        write(world, 0x32a38, step.epoch);
        write(world, 0x795214, step.count);
        std::memcpy(world + 0x13d5a8, step.events.data(), sizeof(step.events));
        host.step = &step;
        host.reply = &out;
        event(owners[i], 1, 1);
        if (!host.valid) return false;
        std::memcpy(out.profile.data(), profile, sizeof(out.profile));
        out.mouse = read<Word>(world, 0x79520c);
        out.joy = read<Word>(world, 0x795210);
        out.epoch = read<Word>(world, 0x32a38);
        out.count = read<Word>(world, 0x795214);
        std::memcpy(out.events.data(), world + 0x13d5a8, sizeof(out.events));
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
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
    for (;;) {
        DispatchRequest request{};
        const auto bytes = std::fread(&request, 1, sizeof(request), stdin);
        if (!bytes && std::feof(stdin)) break;
        if (bytes != sizeof(request)) { CloseHandle(file); return 4; }
        const HMODULE library = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
        if (!library) { CloseHandle(file); return 5; }
        DispatchReply reply{};
        const bool ok = run_dispatch(reinterpret_cast<BYTE*>(library), request, reply);
        FreeLibrary(library);
        if (!ok || std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) {
            CloseHandle(file);
            return 6;
        }
    }
    CloseHandle(file);
    return std::fflush(stdout) ? 7 : 0;
}
