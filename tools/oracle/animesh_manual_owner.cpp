// AniMesh.dll 0x1370 -> World3D.dll 0xec80 -> 0xf100/0xfb40.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/animesh_manual_owner.obj tools/oracle/animesh_manual_owner.cpp /link /OUT:target/oracle/animesh_manual_owner.exe winmm.lib
// Run in the GOG directory with AniMesh.dll and World3D.dll paths as arguments.
// Input is one DWORD equal to 1. Output contains seven shared-profile snapshots.
#define wmain keyboard_replay_main
#include "world3d_manual_keyboard.cpp"
#undef wmain

using SceneEvent = void (__stdcall*)(void*, Word, Word, Word);
constexpr std::size_t profile_words = 0xc7a4 / 4;
constexpr std::size_t stages = 7;
constexpr std::size_t write_limit = 24;
constexpr std::size_t event_limit = 4;
struct Snapshot {
    std::array<Word, profile_words> profile;
    std::array<Word, 2> time, serial, selected, permitted, count;
    Word key, event_count;
    std::array<std::array<Word, 3>, event_limit> events;
    std::array<std::array<std::array<Word, 2>, write_limit>, 2> writes;
};
using SceneReply = std::array<Snapshot, stages>;
static_assert(sizeof(Snapshot) == (profile_words + 10 + 2 + 12 + 4 * write_limit) * 4);

static bool copy_profile(const BYTE* profile, std::array<Word, profile_words>& out) {
    std::memcpy(out.data(), profile, sizeof(out));
    constexpr std::array<std::size_t, 3> first{0x28, 0x442c, 0x6630};
    constexpr std::array<std::size_t, 3> capacity{128, 64, 64};
    const auto base = reinterpret_cast<std::uintptr_t>(profile);
    for (std::size_t slot = 0x88d4 / 4; slot < 0xc754 / 4; ++slot) {
        const auto raw = out[slot];
        if (!raw) continue;
        if (raw < base) return false;
        const auto offset = raw - base;
        bool valid = false;
        for (std::size_t i = 0; i < first.size(); ++i)
            valid |= offset >= first[i] && offset < first[i] + 0x88 * capacity[i] &&
                     (offset - first[i]) % 0x88 == 0;
        if (!valid) return false;
        out[slot] = static_cast<Word>(offset);
    }
    return true;
}

static bool run(BYTE* ani, BYTE* world, SceneReply& reply) {
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const auto set_flags = reinterpret_cast<SetFlags>(world + 0xed20);
    const auto update = reinterpret_cast<Update>(world + 0x10e90);
    const auto clear = reinterpret_cast<Clear>(world + 0x11200);
    const auto scene_event = reinterpret_cast<SceneEvent>(ani + 0x1370);
    BYTE* const iface_a = create("table_1.man", "m1.tbl", nullptr);
    BYTE* const iface_b = create("table_1.man", "m1.tbl", nullptr);
    if (!iface_a || !iface_b || iface_a == iface_b) return false;
    BYTE* const a = iface_a - 4;
    BYTE* const b = iface_b - 4;
    std::array<const BYTE*, 3> keys_a{}, keys_b{};
    if (!stock_bindings(world, a, keys_a) || !stock_bindings(world, b, keys_b) ||
        keys_a != keys_b || read<Word>(a, 0x14) || read<Word>(b, 0x14)) return false;
    for (BYTE* owner : {a, b}) {
        const auto* vtable = read<const BYTE*>(owner, 0);
        if (vtable != world + 0x20b14 || read<const BYTE*>(vtable, 8) != world + 0xec80 ||
            read<const BYTE*>(vtable, 0x10) != world + 0xf100) return false;
    }
    std::array<const void*, 16> methods{};
    methods[0x0c / 4] = reinterpret_cast<const void*>(&read_value);
    methods[0x18 / 4] = reinterpret_cast<const void*>(&set_state);
    methods[0x1c / 4] = reinterpret_cast<const void*>(&tag);
    methods[0x24 / 4] = reinterpret_cast<const void*>(&find);
    Host first{methods.data()}, second{methods.data()};
    first.world = second.world = world;
    for (auto* host : {&first, &second}) {
        BYTE* const owner = host == &first ? a : b;
        write(owner, 0x0c, host);
        write(owner, 0x10, host == &first ? Word{0x101} : Word{0x202});
        write(owner, 0x1c, Word{1});
        for (Word row : weapon_rows) set_flags(owner, row, 3);
        if (host->count > host->writes.size()) return false;
        host->count = 0;
    }
    BYTE* const profile = world + 0xa5948;
    write(profile, 0x20, Word{0x101});
    write(world, 0x7951a8, Word{1});
    write(world, 0x23500, Word{0});
    alignas(void*) std::array<BYTE, 0x188> actor_a{}, actor_b{}, actor_without_man{};
    write(actor_a.data(), 0x184, a);
    write(actor_b.data(), 0x184, b);

    std::size_t stage = 0;
    const auto capture = [&]() {
        if (stage >= stages || first.count > write_limit || second.count > write_limit) return false;
        auto& out = reply[stage++];
        if (!copy_profile(profile, out.profile)) return false;
        const std::array<BYTE*, 2> owners{a, b};
        const std::array<Host*, 2> hosts{&first, &second};
        for (std::size_t i = 0; i < owners.size(); ++i) {
            out.time[i] = read<Word>(owners[i], 0x18);
            out.serial[i] = read<Word>(owners[i], 0x1c);
            for (std::size_t j = 0; j < weapon_rows.size(); ++j) {
                const auto row = weapon_rows[j];
                out.selected[i] |= Word{owners[i][0x5a + 4 * row] != 0} << j;
                out.permitted[i] |= Word{owners[i][0x59 + 4 * row] != 0} << j;
            }
            out.count[i] = hosts[i]->count;
            for (Word j = 0; j < hosts[i]->count; ++j) out.writes[i][j] = hosts[i]->writes[j];
        }
        out.key = world[0x2a490 + 2];
        out.event_count = read<Word>(world, 0x795214);
        if (out.event_count > event_limit) return false;
        std::memcpy(out.events.data(), world + 0x13d5a8, out.event_count * 12);
        return true;
    };
    clear();
    update(WM_KEYDOWN, '1', (2u << 16) | 1u);
    write(world, 0x32a38, Word{91});
    scene_event(actor_without_man.data(), 0x19, 1, 10);
    scene_event(actor_a.data(), 0x19, 0, 11);
    if (!capture()) return false;
    scene_event(actor_a.data(), 0x19, 1, 12);
    clear();
    if (!capture()) return false;
    scene_event(actor_a.data(), 0x19, 1, 12);
    if (!capture()) return false;
    scene_event(actor_a.data(), 6, 1, 13);
    if (!capture()) return false;
    scene_event(actor_b.data(), 0x19, 1, 13);
    if (!capture()) return false;
    update(WM_KEYUP, '1', (0xc002u << 16) | 1u);
    update(WM_KEYDOWN, '1', (2u << 16) | 1u);
    write(world, 0x32a38, Word{93});
    scene_event(actor_b.data(), 0x19, 1, 14);
    clear();
    if (!capture()) return false;
    scene_event(actor_b.data(), 0x19, 1, 15);
    return capture() && stage == stages && first.count == 0 && second.count == 2 &&
           second.writes[0] == std::array<Word, 2>{0, 0} &&
           second.writes[1] == std::array<Word, 2>{1, 2};
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    constexpr std::array<BYTE, 32> world_sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    constexpr std::array<BYTE, 32> ani_sha{
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e,
    };
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    const auto ani = map_gog_image(argv[1], 172032, ani_sha);
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[2], 208896, world_sha, path);
    if (!ani || !file) return 2;
    const auto world = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!world) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 4;
    Word request;
    while (std::fread(&request, 1, sizeof(request), stdin) == sizeof(request)) {
        if (request != 1) return 5;
        SceneReply reply{};
        if (!run(reinterpret_cast<BYTE*>(ani), reinterpret_cast<BYTE*>(world), reply)) return 6;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 7;
        // The fixture has one shared cache per process.
        return std::fflush(stdout) ? 8 : 0;
    }
    return std::feof(stdin) ? 0 : 9;
}
