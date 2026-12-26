// World3D.dll RVA 0x7cb0, class 5, null descriptor. x86 only.
// Build from an x86 Native Tools prompt with /std:c++20 /Od /EHsc /W4 /WX /MT.
// The fixture never enters the native failure path, which displays a dialog.
// The mapped image's data table is configured with a local loader callback.
#include "gog_image.h"
#include <cstdint>
#include <cstdlib>
#include <cstdio>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Request = std::array<Word, 10>;
constexpr size_t EventCount = 16, EventWords = 5;
using Reply = std::array<Word, 3 + 16 + 16 + EventCount * EventWords>;
using Create = Word (__stdcall*)(Word, Word, Word, void*, Word, const Word*, void*);
constexpr Word SceneId = 0x2000, ParentId = 0x3000, InterfaceId = 0x4000, OwnerId = 0x5000;

struct Fixture {
    std::array<Word, 1> scene{}, parent{}, iface{}, owner{};
    std::array<Word, 16> scene_table{}, parent_table{}, iface_table{}, owner_table{};
    std::array<Word, 16> matrix{}, matrix_seen{};
    std::array<std::array<Word, EventWords>, EventCount> events{};
    char name[16] = "camera";
    BYTE* image{};
    const Request* q{};
    Word count{};
    void event(Word kind, Word a = 0, Word b = 0, Word c = 0, Word d = 0) {
        if (count >= events.size()) std::abort();
        events[count++] = {kind, a, b, c, d};
    }
    Word id(const void* ptr) const {
        if (ptr == scene.data()) return SceneId;
        if (ptr == parent.data()) return ParentId;
        if (ptr == iface.data()) return InterfaceId;
        if (ptr == owner.data()) return OwnerId;
        return 0xffffffff;
    }
};
static Fixture* active = nullptr;
static Word& cell(BYTE* image, size_t rva) { return *reinterpret_cast<Word*>(image + rva); }

static void* __stdcall load(const char* name, Word metadata, Word zero, Word sentinel) {
    auto& f = *active;
    f.event(1, name == f.name ? (*f.q)[4] : 0xffffffff, metadata, zero, sentinel);
    return f.owner.data();
}
static Word __fastcall owner_query(void* self, Word iid, Word* out) {
    auto& f = *active;
    f.event(2, f.id(self), iid, *out);
    *out = reinterpret_cast<Word>(f.scene.data());
    return 0x87654321;
}
static void __stdcall set_id(void* self, Word id) { active->event(3, active->id(self), id); }
static void __stdcall set_clock(void* self, Word clock) { active->event(4, active->id(self), clock); }
static void __stdcall set_matrix(void* self, Word selector, const Word* matrix) {
    auto& f = *active;
    f.event(5, f.id(self), selector, matrix == f.matrix.data());
    for (size_t i = 0; i < f.matrix.size(); ++i) f.matrix_seen[i] = matrix[i];
}
static Word __fastcall scene_query(void* self, Word iid, Word* out) {
    auto& f = *active;
    f.event(6, f.id(self), iid);
    *out = (*f.q)[3] ? reinterpret_cast<Word>(f.iface.data()) : 0;
    return (*f.q)[3] ? 0x80000000 : 0;
}
static void __stdcall add_child(void* self, void* child, Word joint) {
    auto& f = *active;
    f.event(7, f.id(self), f.id(child), joint);
}
// The pushed zero is consumed by bind_controller, not by this fastcall.
static Word __fastcall parent_id(void* self) {
    auto& f = *active;
    f.event(8, f.id(self));
    return (*f.q)[8];
}
static void __stdcall bind_controller(void* self, Word id, Word zero) {
    auto& f = *active;
    f.event(9, f.id(self), id, zero);
}
static void __stdcall message(void* self, Word a, Word b, Word c) {
    auto& f = *active;
    f.event(10, f.id(self), a, b, c);
    if (a == 6 && b == 7 && c == 0) cell(f.image, 0x32a38) = (*f.q)[7];
}

static bool run(BYTE* image, const Request& q, Reply& reply) {
    if (q[0] > 1 || q[2] > 1 || q[3] > 1) return false;
    Fixture f{};
    f.image = image; f.q = &q;
    for (size_t i = 0; i < f.matrix.size(); ++i) f.matrix[i] = q[9] + Word(i) * 0x9e3779b9u;
    f.matrix_seen.fill(0xa5a5a5a5);
    f.scene_table[0] = reinterpret_cast<Word>(&scene_query);
    f.scene_table[0x1c / 4] = reinterpret_cast<Word>(&set_matrix);
    f.scene_table[0x28 / 4] = reinterpret_cast<Word>(&set_id);
    f.scene_table[0x34 / 4] = reinterpret_cast<Word>(&message);
    f.scene_table[0x38 / 4] = reinterpret_cast<Word>(&set_clock);
    f.parent_table[0x10 / 4] = reinterpret_cast<Word>(&add_child);
    f.parent_table[0x24 / 4] = reinterpret_cast<Word>(&parent_id);
    f.iface_table[0x24 / 4] = reinterpret_cast<Word>(&bind_controller);
    f.owner_table[0] = reinterpret_cast<Word>(&owner_query);
    f.scene[0] = reinterpret_cast<Word>(f.scene_table.data());
    f.parent[0] = reinterpret_cast<Word>(f.parent_table.data());
    f.iface[0] = reinterpret_cast<Word>(f.iface_table.data());
    f.owner[0] = reinterpret_cast<Word>(f.owner_table.data());
    auto* row = reinterpret_cast<Word*>(image + 0x666b8);
    row[0] = 2; row[1] = 0; row[2] = 0; row[3] = reinterpret_cast<Word>(&load);
    cell(image, 0x795284) = 1;
    cell(image, 0x795288) = 0;
    cell(image, 0x32a38) = q[6];
    active = &f;
    const Word result = reinterpret_cast<Create>(image + 0x7cb0)(
        5, reinterpret_cast<Word>(f.name), q[5], q[0] ? f.parent.data() : nullptr, q[1],
        q[2] ? f.matrix.data() : nullptr, nullptr);
    if (result != reinterpret_cast<Word>(f.scene.data()) ||
        cell(image, 0x795288) != reinterpret_cast<Word>(f.owner.data()) ||
        row[0] != 2 || row[1] || row[2] || row[3] != reinterpret_cast<Word>(&load) ||
        cell(image, 0x795284) != 1 ||
        f.scene[0] != reinterpret_cast<Word>(f.scene_table.data()) ||
        f.parent[0] != reinterpret_cast<Word>(f.parent_table.data()) ||
        f.iface[0] != reinterpret_cast<Word>(f.iface_table.data()) ||
        f.owner[0] != reinterpret_cast<Word>(f.owner_table.data())) return false;
    reply[0] = SceneId; reply[1] = OwnerId; reply[2] = f.count;
    size_t at = 3;
    for (Word v : f.matrix_seen) reply[at++] = v;
    for (Word v : f.matrix) reply[at++] = v;
    for (const auto& event : f.events) for (Word v : event) reply[at++] = v;
    active = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE module = map_gog_image(argv[1], 208896, {
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e});
    if (!module) return 3;
    for (;;) {
        Request q;
        const size_t n = std::fread(q.data(), 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        Reply reply{};
        if (n != sizeof(q) || !run(reinterpret_cast<BYTE*>(module), q, reply) ||
            std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}
