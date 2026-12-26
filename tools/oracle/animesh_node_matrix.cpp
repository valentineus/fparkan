// AniMesh.dll RVAs 0x65a0 and 0x5320 with a bounded scene.
// 172032 bytes, SHA-256 65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e.
// From the repository root in an x86 Native Tools command prompt:
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_node_matrix.cpp /Fe:target\tmp\animesh-node-matrix.exe /Fo:target\tmp\animesh-node-matrix.obj
// target\tmp\animesh-node-matrix.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll"

#include "gog_image.h"
#include <cstdint>
#include <cstdio>

using Word = std::uint32_t;
using GetMatrix = Word (__stdcall*)(void*, Word, Word, Word*);
using Row = std::array<Word, 0x130 / 4>;
using Mesh = std::array<Word, 0x200 / 4>;

struct Case {
    const char* name;
    Word node, mode, ordered, dirty;
    bool rebind;
};

struct Fixture {
    Mesh mesh{};
    alignas(16) Row rows[2]{}, changed_rows[2]{};
    Row* ordered{};
    void** owner_table{};
    Word calls{};
    bool rebind{};
};

static Fixture* current;
alignas(16) static unsigned char host[512], result[512];
static unsigned short cw = 0x007f;

static Word __stdcall query_empty_children(void*, void** out) {
    auto& f = *current;
    *out = nullptr;
    ++f.calls;
    if (f.rebind && f.calls == 2) {
        f.mesh[0x1a8 / 4] = reinterpret_cast<Word>(f.changed_rows);
        f.mesh[0x1ac / 4] = 0xaabb0010;
    }
    return 0;
}

static bool run(GetMatrix entry, const Case& input, BYTE* image) {
    Fixture fixture{};
    for (size_t i = 0; i < fixture.mesh.size(); ++i) fixture.mesh[i] = 0x53120000 + Word(i);
    for (Word i = 0; i < fixture.rows[0].size(); ++i) {
        fixture.rows[0][i] = 0x11000000 + i;
        fixture.rows[1][i] = 0x22000000 + i;
        fixture.changed_rows[0][i] = 0x33000000 + i;
        fixture.changed_rows[1][i] = 0x44000000 + i;
    }
    void* table[7]{};
    table[0x18 / 4] = reinterpret_cast<void*>(&query_empty_children);
    fixture.owner_table = table;
    fixture.ordered = &fixture.rows[0];
    fixture.rebind = input.rebind;
    fixture.mesh[0x1c / 4] = reinterpret_cast<Word>(&fixture.owner_table);
    fixture.mesh[0x1a8 / 4] = reinterpret_cast<Word>(fixture.rows);
    fixture.mesh[0x1ac / 4] = 2;
    fixture.mesh[0x1b8 / 4] = reinterpret_cast<Word>(&fixture.ordered);
    fixture.mesh[0x1bc / 4] = input.ordered;
    fixture.mesh[0x1e4 / 4] = 0;
    fixture.mesh[0x1e8 / 4] = 0x3f800000;
    fixture.mesh[0x1ec / 4] = 0x3f800000;
    fixture.mesh[0x1f0 / 4] = 0;
    fixture.mesh[0x1f4 / 4] = 0x3f000000;
    fixture.mesh[0x1f8 / 4] = 0x3f800000;
    fixture.mesh[0x1fc / 4] = 0x13570000 | input.dirty;
    fixture.rows[0][0x18 / 4] = 0xffffffff;
    fixture.rows[0][0x110 / 4] = 1;
    const auto before = fixture;
    current = &fixture;
    Word out = 0xfedcba98;
    Word returned = 0;
    Word* mesh = fixture.mesh.data();
    Word* output = &out;
    const Word node = input.node, mode = input.mode;
    __asm {
        fxsave host
        fninit
        fldcw cw
        push output
        push mode
        push node
        push mesh
        call entry
        mov returned, eax
        fxsave result
        fxrstor host
    }
    current = nullptr;
    const Word initial_base = reinterpret_cast<Word>(fixture.rows);
    const Word changed_base = reinterpret_cast<Word>(fixture.changed_rows);
    const Word after_base = fixture.mesh[0x1a8 / 4];
    const Word mapped_base = after_base == initial_base ? 0x4000 : after_base == changed_base ? 0x6000 : 0;
    if (!mapped_base) return false;
    if (out == reinterpret_cast<Word>(image + 0x25d88)) out = 0x10025d88;
    else if (mode == 0 || mode == 2) out = mapped_base + (out - after_base);
    std::printf("%s eax=%08x out=%08x base=%08x count=%08x dirty=%08x calls=%u sw=%02x%02x tw=%02x\n",
                input.name, returned, out, mapped_base, fixture.mesh[0x1ac / 4], fixture.mesh[0x1fc / 4],
                fixture.calls, unsigned(result[3]), unsigned(result[2]), unsigned(result[4]));
    for (size_t i = 0; i < fixture.mesh.size(); ++i) {
        if (i == 0x1a8 / 4 || i == 0x1ac / 4 || i == 0x1fc / 4) continue;
        if (before.mesh[i] != fixture.mesh[i]) return false;
    }
    for (size_t i = 0; i < std::size(fixture.rows); ++i) {
        if (before.rows[i] != fixture.rows[i] || before.changed_rows[i] != fixture.changed_rows[i]) return false;
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const HMODULE module = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!module) return 2;
    auto* image = reinterpret_cast<BYTE*>(module);
    // This isolated loader skips module startup. Exercise the actual initializer,
    // including all off-diagonal stores, before asking for the shared address.
    auto* matrix = reinterpret_cast<Word*>(image + 0x25d88);
    const Word before = matrix[-1], after = matrix[16];
    for (Word i = 0; i < 16; ++i) matrix[i] = 0xa5a50000 + i;
    reinterpret_cast<void(__cdecl*)()>(image + 0x65a0)();
    if (matrix[-1] != before || matrix[16] != after) return 4;
    std::printf("identity");
    for (Word i = 0; i < 16; ++i) std::printf(" %08x", matrix[i]);
    std::putchar('\n');
    const auto entry = reinterpret_cast<GetMatrix>(image + 0x5320);
    const Case cases[] = {
        {"identity_skips_refresh", 1, 1, 1, 9, true},
        {"local_clean", 1, 0, 1, 0, false},
        {"world_clean", 1, 2, 1, 0, false},
        {"local_rebind", 1, 0, 1, 9, true},
        {"world_rebind", 1, 2, 1, 9, true},
        {"other_rebind", 1, 3, 1, 9, true},
        {"empty_order_keeps_dirty", 0, 0, 0, 9, false},
        {"wrapped_index", 0xffffffff, 2, 0, 0, false},
    };
    for (const auto& c : cases) if (!run(entry, c, image)) return 3;
    return 0;
}
