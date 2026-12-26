// AniMesh.dll 0xae10, 0x17760, 0x17d60 and 0x17d70.
// Build with x86 MSVC /std:c++20 /Od /EHsc /W4 /WX. Pass AniMesh.dll --stdio.
// Fixed little-endian requests and replies match owner_mesh/events/tests.rs.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == sizeof(Word));
using Request = std::array<Word, 16>;
using Reply = std::array<Word, 36>;
using Broadcast = void (__thiscall*)(void*, Word, Word, const void*);
using Latch = Word (__stdcall*)(Word*, Word*);
using GetState = Word (__fastcall*)(Word*);
using SetState = void (__stdcall*)(Word*, Word);

struct Child {
    Word* vtable;
    Word id;
    Word joint;
};
struct Changed {
    Word reserved;
    const Word* entries;
    Word count;
    Word capacity;
};
static_assert(sizeof(Changed) == 16);

struct Fixture {
    alignas(16) std::array<Word, 0x800 / 4> scene{};
    alignas(16) std::array<Word, 0x300 / 4> mesh{};
    std::array<Word, 0x54 / 4> child_slots{};
    std::array<Word, 0x1c / 4> scene_slots{};
    std::array<Child, 6> children{};
    std::array<Child*, 3> old_table{}, new_table{};
    std::array<std::array<Word, 4>, 6> calls{};
    Word call_count = 0, latches = 0, mutations = 0;
    Latch native_latch = nullptr;
    void record(Word type, Word receiver, Word argument, Word kind) {
        if (call_count >= calls.size()) std::abort();
        calls[call_count++] = {type, receiver, argument, kind};
    }
};
static Fixture* active = nullptr;

static Word __stdcall latch(Word* scene, Word* output) {
    ++active->latches;
    return active->native_latch(scene, output);
}
static Word __stdcall joint(Child* child) {
    auto& f = *active;
    f.record(1, child->id, child->joint, 0);
    if ((f.mutations & 1) && child->id == 11) {
        f.scene[0x10 / 4] = reinterpret_cast<Word>(f.new_table.data());
        f.scene[0x14 / 4] = 1;
        f.old_table[0] = &f.children[3];
    }
    return child->joint;
}
static void __stdcall notify(Child* receiver, Child* source, Word kind) {
    auto& f = *active;
    f.record(2, receiver->id, source->id, kind);
    if ((f.mutations & 2) && receiver->id == 21) f.old_table[1] = &f.children[4];
    if ((f.mutations & 4) && receiver->id == 11) {
        f.scene[0x10 / 4] = reinterpret_cast<Word>(f.new_table.data());
        f.scene[0x14 / 4] = 1;
        f.old_table[1] = &f.children[4];
    }
}

static bool run(const Request& q, Reply& out, BYTE* image) {
    // Mode 1 reserves the native -1 selector for mode 2. All pointers below
    // refer to local arrays, and the count never exceeds their capacity.
    if (q[0] > 2 || q[1] > 3 || q[4] > 7 || q[5] > 3 ||
        (q[0] == 1 && q[2] == UINT32_MAX)) return false;
    Fixture f{};
    active = &f;
    f.mutations = q[4];
    f.native_latch = reinterpret_cast<Latch>(image + 0x17760);
    f.child_slots[0x40 / 4] = reinterpret_cast<Word>(&joint);
    f.child_slots[0x50 / 4] = reinterpret_cast<Word>(&notify);
    f.scene_slots[0x18 / 4] = reinterpret_cast<Word>(&latch);
    const std::array<Word, 6> ids{11, 12, 13, 21, 22, 31};
    for (unsigned i = 0; i < ids.size(); ++i) {
        f.children[i] = {f.child_slots.data(), ids[i], q[9 + i]};
    }
    f.old_table = {&f.children[0], &f.children[1], &f.children[2]};
    f.new_table = {&f.children[5], &f.children[1], &f.children[2]};
    f.scene[0] = reinterpret_cast<Word>(f.scene_slots.data());
    f.scene[0x10 / 4] = reinterpret_cast<Word>(f.old_table.data());
    f.scene[0x14 / 4] = q[1];
    f.mesh[0x1c / 4] = reinterpret_cast<Word>(f.scene.data());
    f.scene[0x120 / 4] = 0xa5a5a5a5;
    const auto get_state = reinterpret_cast<GetState>(image + 0x17d60);
    const auto set_state = reinterpret_cast<SetState>(image + 0x17d70);
    out[34] = get_state(f.scene.data());
    set_state(f.scene.data(), q[15]);
    out[33] = get_state(f.scene.data());
    const Changed changed{0, q.data() + 6, q[5], 3};
    const auto broadcast = reinterpret_cast<Broadcast>(image + 0xae10);
    broadcast(f.mesh.data(), q[0] == 1 ? q[2] : UINT32_MAX, q[3],
              q[0] == 0 ? &changed : nullptr);
    out[0] = f.call_count;
    for (Word i = 0; i < f.call_count; ++i)
        for (unsigned j = 0; j < 4; ++j) out[1 + i * 4 + j] = f.calls[i][j];
    const Word backing = f.scene[0x10 / 4];
    if (backing == reinterpret_cast<Word>(f.old_table.data())) out[25] = 0;
    else if (backing == reinterpret_cast<Word>(f.new_table.data())) out[25] = 1;
    else return false;
    out[26] = f.scene[0x14 / 4];
    // Only normalize the six known child identities.
    for (unsigned i = 0; i < 3; ++i) {
        bool old_found = false, new_found = false;
        for (auto& child : f.children) {
            if (f.old_table[i] == &child) { out[27 + i] = child.id; old_found = true; }
            if (f.new_table[i] == &child) { out[30 + i] = child.id; new_found = true; }
        }
        if (!old_found || !new_found) return false;
    }
    out[35] = f.latches;
    active = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0 ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    for (;;) {
        Request request;
        const size_t n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        Reply reply{};
        if (n != sizeof(request) || !run(request, reply, image) ||
            std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}
