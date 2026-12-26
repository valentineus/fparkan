// World3D.dll 0xb300 through the AniMesh.dll 0x1370 scene event.
// Build x86 from the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/animesh_manual_attachment.obj tools/oracle/animesh_manual_attachment.cpp /link /OUT:target/oracle/animesh_manual_attachment.exe winmm.lib
// Run in the GOG directory with absolute AniMesh.dll and World3D.dll paths.
#define wmain keyboard_replay_main
#include "world3d_manual_keyboard.cpp"
#undef wmain

using SceneEvent = Word (__stdcall*)(void*, Word, Word, Word);
using Scene = std::array<BYTE, 0x324>;
constexpr std::size_t profile_words = 0xc7a4 / 4;
constexpr std::size_t stages = 8;
struct Snapshot {
    std::array<Word, 0x170 / 4> man;
    std::array<Word, profile_words> profile;
    Word eax, count;
    std::array<Word, 2> selectors;
};
using AttachmentReply = std::array<Snapshot, stages>;
static_assert(sizeof(Snapshot) == (0x170 / 4 + profile_words + 4) * 4);

struct Query {
    const void* const* methods;
    BYTE* owner;
    BYTE* replacement;
    BYTE* control;
    Word mode{};
    Word count{};
    std::array<Word, 2> selectors{};
};

static Word __fastcall delegated_query(Query* query, Word selector, Word* out) {
    if (query->count < query->selectors.size()) query->selectors[query->count] = selector;
    ++query->count;
    if (query->mode == 1) {
        if (selector == 0x0a) *out = 0xface1234;
        if (selector == 0x202) *out = reinterpret_cast<Word>(query->control);
    }
    if (query->mode == 2 && selector == 0x0a) write(query->owner, 8, query->replacement);
    return 0;
}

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

static bool run(BYTE* ani, BYTE* world, AttachmentReply& reply) {
    const auto create = reinterpret_cast<Create>(world + 0xb230);
    const auto event = reinterpret_cast<SceneEvent>(ani + 0x1370);
    const BYTE* const vtable = ani + 0x201d4;
    if (read<const BYTE*>(vtable, 0) != ani + 0x1320 ||
        read<const BYTE*>(vtable, 0x34) != ani + 0x1370) return false;
    alignas(void*) Scene actor{}, replacement{};
    alignas(void*) std::array<Word, 2> control{};
    write(actor.data(), 0, vtable);
    write(replacement.data(), 0, vtable);
    BYTE* const iface = create("table_1.man", "m1.tbl", actor.data());
    if (!iface) return false;
    BYTE* const man = iface - 4;
    if (read<const BYTE*>(man, 0) != world + 0x20b14 ||
        read<BYTE*>(man, 8) != actor.data()) return false;
    std::array<const BYTE*, 3> keys{};
    if (!stock_bindings(world, man, keys) || read<Word>(man, 0x14)) return false;
    BYTE* const profile = world + 0xa5948;
    const auto key = static_cast<std::size_t>(keys[0] - profile);
    write(profile, key + 0x80, Word{1});
    write(profile, key + 0x84, Word{0x87654321});
    write(profile, 0x20, Word{0x12345678});
    write(man, 0x0c, static_cast<Word>(0));
    write(man, 0x10, Word{0});
    write(actor.data(), 0x184, man);
    write(actor.data(), 0x1c0, Word{0xabcd1234});
    write(actor.data(), 0x320, &control[0]);
    write(replacement.data(), 0x320, &control[1]);
    for (Word i = 0; i < 0x46; ++i) write(man, 0x58 + 4 * i, Word{0xdead0000} + i);

    const std::array<const void*, 1> methods{reinterpret_cast<const void*>(&delegated_query)};
    Query query{methods.data(), man, replacement.data(), reinterpret_cast<BYTE*>(&control[1])};
    std::size_t stage = 0;
    const auto capture = [&](Word eax) {
        if (stage >= stages || query.count > 2) return false;
        auto& out = reply[stage++];
        std::memcpy(out.man.data(), man, sizeof(out.man));
        for (std::size_t i : {std::size_t{0}, std::size_t{1}}) {
            const auto raw = out.man[i];
            const auto base = reinterpret_cast<Word>(world);
            if (raw < base || raw >= base + 0x80000) return false;
            out.man[i] = raw - base;
        }
        const auto actor_ptr = read<BYTE*>(man, 8);
        if (actor_ptr == actor.data()) out.man[2] = 1;
        else if (actor_ptr == replacement.data()) out.man[2] = 2;
        else return false;
        const auto control_ptr = read<Word>(man, 0x0c);
        if (!control_ptr) out.man[3] = 0;
        else if (control_ptr == reinterpret_cast<Word>(&control[0])) out.man[3] = 1;
        else if (control_ptr == reinterpret_cast<Word>(&control[1])) out.man[3] = 2;
        else return false;
        if (!copy_profile(profile, out.profile)) return false;
        out.eax = eax;
        out.count = query.count;
        out.selectors = query.selectors;
        query.count = 0;
        query.selectors = {};
        return true;
    };
    const auto fire = [&](Word argument) { return event(actor.data(), 0x19, 4, argument); };
    if (!capture(0)) return false;
    if (!capture(fire(0))) return false;
    write(actor.data(), 0x1c0, Word{0});
    write(actor.data(), 0x320, Word{0});
    if (!capture(fire(0))) return false;
    write(actor.data(), 0x1c0, Word{0xabcd1234});
    write(actor.data(), 0x320, &control[0]);
    if (fire(0) != 1) return false;
    write(actor.data(), 4, &query);
    if (!capture(fire(0))) return false;
    query.mode = 1;
    if (!capture(fire(0))) return false;
    query.mode = 2;
    if (!capture(fire(0))) return false;
    if (!capture(fire(1))) return false;
    write(man, 0x14, Word{0xffff'ffff});
    write(man, 0x58 + 4 * 0x45, Word{0x42350289});
    return capture(fire(0x80000000)) && stage == stages;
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
    if (std::fread(&request, 1, sizeof(request), stdin) != sizeof(request) || request != 1)
        return 5;
    AttachmentReply reply{};
    if (!run(reinterpret_cast<BYTE*>(ani), reinterpret_cast<BYTE*>(world), reply)) return 6;
    if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 7;
    return std::fflush(stdout) ? 8 : 0;
}
