// AniMesh.dll RVA 0x8b30 with native FastProc and controlled node/event tables.
// From the repository root in an x86 Native Tools command prompt:
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_pose_cache.cpp /Fe:target\tmp\animesh-pose-cache.exe /Fo:target\tmp\animesh-pose-cache.obj
// target\tmp\animesh-pose-cache.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll"

#include "gog_animesh.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using Row = std::array<Word, 0x130 / 4>;
using Matrix = std::array<Word, 16>;
using Refresh = void (__thiscall*)(void*);

struct Child { void** table; Word id; };
struct Fixture {
    alignas(16) std::array<Word, 0x200 / 4> mesh{};
    alignas(16) Row rows[3]{};
    Row* order[3]{};
    Row* rebound_order[3]{};
    void** owner_table{};
    Child children[2]{};
    Child* listed[2]{};
    Word* length{};
    Word queries{}, events[2]{};
    bool rebind{};
};

static Fixture* active;
alignas(16) static unsigned char host[512], result[512];
static unsigned char fp[108];
static unsigned short cw = 0x007f;
static Word csr = 0x1f80;

static Word __stdcall children(void*, Child*** out) {
    ++active->queries;
    *out = active->listed;
    return 2;
}

static Word __stdcall child_id(Child* self) { return self->id; }

static void __stdcall event(Child* self, Child* source, Word kind) {
    if (self != source || kind < 4 || kind > 5) std::abort();
    active->events[kind - 4] |= 1u << self->id;
    if (kind == 4 && active->rebind) {
        active->mesh[0x1b8 / 4] = reinterpret_cast<Word>(active->rebound_order);
        active->mesh[0x1bc / 4] = 1;
        active->mesh[0x1fc / 4] |= 0x0100;
        Word flags;
        __asm stmxcsr flags
        flags |= 2;
        __asm ldmxcsr flags
    }
    if (kind == 5 && active->rebind) {
        __asm { fld1 }
        __asm { fstp st(0) }
        *active->length = 0x12345678;
    }
}

static void run(Refresh entry, Word& length, const char* label, Word dirty, bool rebind, bool scaled = false) {
    constexpr Word one = 0x3f800000;
    Fixture f{};
    const Matrix root{0,one,0,0x41880000, 0xbf800000,0,0,0x41200000, 0,0,one,0x3e000000, 0,0,0,one};
    const Matrix unit{one,0,0,0, 0,one,0,0, 0,0,one,0, 0,0,0,one};
    std::memcpy(f.mesh.data() + 0x164 / 4, root.data(), sizeof(root));
    for (Word i = 0; i < 3; ++i) {
        auto& row = f.rows[i];
        row[0x18 / 4] = i == 1 ? 0xffffffff : 1;
        row[0x110 / 4] = (i == 2 ? 0 : 0x01000000) | (i == 0 ? 0 : 2);
        for (Word offset : {0x20u, 0x60u, 0xa0u}) {
            std::memcpy(row.data() + offset / 4, unit.data(), sizeof(unit));
            row[offset / 4 + 3] = 0x40000000 + i * 0x00400000 + offset;
            row[offset / 4 + 7] = 0xc0000000 + i * 0x00400000 + offset;
            row[offset / 4 + 11] = 0x3e000000 + i * 0x00400000 + offset;
        }
        constexpr Word q[] = {0x3f7ee1d2,0xbdb92a62,0x3cbbc228,0, 0x3f7f72ef,0xbd81f48e,0x3c83c667,0};
        std::memcpy(row.data() + 0xe0 / 4, q, sizeof(q));
    }
    void* owner_table[7]{};
    owner_table[6] = reinterpret_cast<void*>(&children);
    f.owner_table = owner_table;
    void* child_table[21]{};
    child_table[0x40 / 4] = reinterpret_cast<void*>(&child_id);
    child_table[0x50 / 4] = reinterpret_cast<void*>(&event);
    f.children[0] = Child{child_table, 0};
    f.children[1] = Child{child_table, 2};
    f.listed[0] = &f.children[0];
    f.listed[1] = &f.children[1];
    f.order[0] = &f.rows[1]; f.order[1] = &f.rows[2]; f.order[2] = &f.rows[0];
    f.rebound_order[0] = &f.rows[1]; f.rebound_order[1] = &f.rows[0]; f.rebound_order[2] = &f.rows[2];
    f.rebind = rebind;
    f.mesh[0x1c / 4] = reinterpret_cast<Word>(&f.owner_table);
    f.mesh[0x1a8 / 4] = reinterpret_cast<Word>(f.rows);
    f.mesh[0x1ac / 4] = 3;
    f.mesh[0x1b8 / 4] = reinterpret_cast<Word>(f.order);
    f.mesh[0x1bc / 4] = 3;
    f.mesh[0x1f4 / 4] = 0x3f18ead5;
    f.mesh[0x1f8 / 4] = one;
    f.mesh[0x1fc / 4] = dirty;
    struct Key { Word position[3], frame; std::int16_t wxyz[4]; };
    static_assert(sizeof(Key) == 24);
    alignas(16) std::array<Word, 0xa0 / 4> model{};
    std::uint16_t res1[19]{}, frame_map[1]{};
    const Key key{{0x3fa80000,0xc00a0022,0x80000000}, 0, {32767, 0, 0, 0}};
    if (scaled) {
        model[0] = reinterpret_cast<Word>(res1);
        model[0x18 / 4] = reinterpret_cast<Word>(&key);
        model[0x1c / 4] = reinterpret_cast<Word>(frame_map);
        model[0x9c / 4] = 1;
        f.rows[0][0x12c / 4] = reinterpret_cast<Word>(model.data());
        f.rows[0][0x11c / 4] = one;
        f.mesh[0x154 / 4] = 1;
        f.mesh[0x158 / 4] = 0x3f000000;
        f.mesh[0x15c / 4] = 0x40200000;
        f.mesh[0x160 / 4] = 0xbf800000;
    }
    length = 0x41040000;
    f.length = &length;
    active = &f;
    auto* receiver = f.mesh.data();
    __asm {
        fxsave host
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw cw
        ldmxcsr csr
        mov ecx, receiver
        call entry
        fxsave result
        fnsave fp
        fxrstor host
    }
    active = nullptr;
    Word mxcsr;
    std::memcpy(&mxcsr, result + 24, sizeof(mxcsr));
    std::printf("%s %08x %08x %08x %08x %08x %08x %08x %02x%02x %02x%02x\n",
        label, f.mesh[0x1fc / 4], f.mesh[0x1bc / 4], f.queries, f.events[0], f.events[1], length, mxcsr,
        unsigned(fp[5]), unsigned(fp[4]), unsigned(fp[9]), unsigned(fp[8]));
    for (const auto& row : f.rows) {
        for (size_t at = 0; at < row.size(); ++at) {
            Word word = row[at];
            if (scaled && &row == &f.rows[0] && at == 0x12c / 4) {
                if (word != reinterpret_cast<Word>(model.data())) std::abort();
                word = 0x1000;
            }
            std::printf("%08x ", word);
        }
        std::puts("");
    }
    for (unsigned i = 28; i < sizeof(fp); ++i) std::printf("%02x", unsigned(fp[i]));
    std::puts("");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    if (!image) return 2;
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"NGI32.dll"));
    auto** fast = *reinterpret_cast<void***>(image + 0x200f4);
    if (!ngi || !fast || fast[0x58 / 4] != ngi + 0x15d80 || fast[0x3c / 4] != ngi + 0x17d70 ||
        fast[0x70 / 4] != ngi + 0x1c620 || fast[0x38 / 4] != ngi + 0x1d830) return 3;
    auto& cell = *reinterpret_cast<Word*>(ngi + 0x3722c);
    const auto refresh = reinterpret_cast<Refresh>(image + 0x8b30);
    run(refresh, cell, "warm", 0, false);
    run(refresh, cell, "forced", 0x0100, false);
    run(refresh, cell, "selective", 1, false);
    run(refresh, cell, "rebound", 1, true);
    run(refresh, cell, "scaled_sample", 1, false, true);
    return 0;
}
