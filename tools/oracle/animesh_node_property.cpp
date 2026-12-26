// AniMesh.dll RVA 0x51f0. Build for x86 with MSVC. The --stdio protocol
// accepts raw Res1 and Res2 words, and returns both calls' shared storage and
// the complete x87 stack. No game resources are needed by the runner.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:SSE2 animesh_node_property.cpp
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Property = Word (__stdcall*)(Word*, Word, Word, Word**);
static_assert(sizeof(void*) == 4, "x86 only");

struct Request {
    Word selectors[2], initial_address, geometry, metadata, flags, link, node;
    std::int32_t stage;
    Word scale[3], has_rows;
    std::uint16_t rows[2 * 19];
    Word slots[19][17];
    std::uint16_t status, tags;
    BYTE st[80];
};
struct Step {
    Word result, address, geometry, metadata;
    std::uint16_t status, tags;
    BYTE st[80];
};
struct Response { Step steps[2]; };
static_assert(sizeof(Request) == 0x5e0 && sizeof(Step) == 0x64 && sizeof(Response) == 0xc8);

struct Directory { std::uint16_t* rows; Word unused; Word* slots; };
struct FpuImage { BYTE bytes[108]; };

static void save_fpu(FpuImage& image) {
    BYTE* p = image.bytes;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
    }
}
static void restore_fpu(const FpuImage& image) {
    const BYTE* p = image.bytes;
    __asm {
        mov eax, p
        frstor [eax]
    }
}
static void word_at(Word* words, unsigned offset, Word value) {
    words[offset / 4] = value;
}

// Reject inputs that would dereference outside the constructed native objects.
static bool valid(const Request& q) {
    if (q.initial_address > 2 || q.node > 1 || q.stage < 0 || q.stage > 2 || q.has_rows > 1)
        return false;
    const bool empty = q.tags == 0xffff && (q.status & 0x3800) == 0;
    const bool live = q.tags == 0x3fff && (q.status & 0x3800) == 0x3800;
    if ((!empty && !live) || (q.status & ~0x7f3fU)) return false;
    if (live) {
        std::uint16_t exponent;
        std::memcpy(&exponent, q.st + 8, 2);
        if (!(exponent & 0x7fff) || (exponent & 0x7fff) == 0x7fff || !(q.st[7] & 0x80))
            return false;
    }
    for (Word selector : q.selectors) {
        if (selector == 0x0e && !q.has_rows) return false;
        if ((selector == 0x0f || selector == 0x10) && q.has_rows) {
            const Word slot = q.rows[q.node * 19 + Word(q.stage) * 5 + 4];
            if (slot != 0xffff && slot >= 19) return false;
        }
    }
    return true;
}

static bool run_case(BYTE* base, const Request& q, Response& response) {
    if (!valid(q)) return false;
    const auto property = reinterpret_cast<Property>(base + 0x51f0);
    auto* const geometry = reinterpret_cast<Word*>(base + 0x25e84);
    auto* const metadata = reinterpret_cast<Word*>(base + 0x25e88);
    Word sentinel = 0xa51c5678;
    Word* out = q.initial_address == 1 ? geometry : q.initial_address == 2 ? metadata : &sentinel;
    std::array<Word, 0x1b0 / 4> mesh{};
    std::array<Word, 2 * 0x130 / 4> nodes{};
    std::array<std::uint16_t, 2 * 19> rows;
    std::array<Word, 19 * 17> slots;
    std::memcpy(rows.data(), q.rows, sizeof(q.rows));
    std::memcpy(slots.data(), q.slots, sizeof(q.slots));
    Directory directory{q.has_rows ? rows.data() : nullptr, 0, slots.data()};
    Word* const node = nodes.data() + 0x130 / 4;
    word_at(node, 0x08, q.node);
    word_at(node, 0x14, q.flags);
    word_at(node, 0x18, q.link);
    word_at(node, 0x1c, static_cast<Word>(q.stage));
    word_at(node, 0x12c, reinterpret_cast<Word>(&directory));
    word_at(mesh.data(), 0x1a8, reinterpret_cast<Word>(nodes.data()));
    word_at(mesh.data(), 0x1ac, 2);
    std::memcpy(mesh.data() + 0x158 / 4, q.scale, sizeof(q.scale));
    const auto original_mesh = mesh;
    const auto original_nodes = nodes;
    const auto original_rows = rows;
    const auto original_slots = slots;
    *geometry = q.geometry;
    *metadata = q.metadata;

    FpuImage initial{};
    const std::uint16_t control = 0x007f;
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &q.status, 2);
    std::memcpy(initial.bytes + 8, &q.tags, 2);
    std::memcpy(initial.bytes + 28, q.st, sizeof(q.st));
    restore_fpu(initial);
    for (unsigned i = 0; i < 2; ++i) {
        Step& step = response.steps[i];
        step.result = property(mesh.data(), 1, q.selectors[i], &out);
        FpuImage after{};
        save_fpu(after);
        if (out != &sentinel && out != geometry && out != metadata) return false;
        step.address = out == geometry ? 1 : out == metadata ? 2 : 0;
        step.geometry = *geometry;
        step.metadata = *metadata;
        std::memcpy(&step.status, after.bytes + 4, 2);
        std::memcpy(&step.tags, after.bytes + 8, 2);
        std::memcpy(step.st, after.bytes + 28, sizeof(step.st));
        if (sentinel != 0xa51c5678 || mesh != original_mesh || nodes != original_nodes ||
            rows != original_rows || slots != original_slots) return false;
    }
    return true;
}

// Separate integer-only queries over a native mesh and its 0x130-byte nodes.
struct ComponentRequest { Word length, component, ids[64]; };
struct ComponentResponse { Word first, count; };
static_assert(sizeof(ComponentRequest) == 66 * sizeof(Word));
static_assert(sizeof(ComponentResponse) == 2 * sizeof(Word));
using ComponentQuery = Word (__stdcall*)(Word*, Word);

static bool run_component_case(BYTE* base, const ComponentRequest& q, ComponentResponse& response) {
    if (q.length > 64) return false;
    std::array<Word, 0x1b0 / 4> mesh{};
    std::array<Word, 64 * 0x130 / 4> nodes{};
    for (Word i = 0; i < q.length; ++i) nodes[i * (0x130 / 4)] = q.ids[i];
    word_at(mesh.data(), 0x1a8, q.length ? reinterpret_cast<Word>(nodes.data()) : 0);
    word_at(mesh.data(), 0x1ac, q.length);
    const auto original_mesh = mesh;
    const auto original_nodes = nodes;
    const auto first = reinterpret_cast<ComponentQuery>(base + 0x5780);
    const auto count = reinterpret_cast<ComponentQuery>(base + 0x57c0);
    response.first = first(mesh.data(), q.component);
    if (mesh != original_mesh || nodes != original_nodes) return false;
    response.count = count(mesh.data(), q.component);
    return mesh == original_mesh && nodes == original_nodes;
}

static int component_stdio(BYTE* base) {
    for (;;) {
        ComponentRequest q;
        const size_t n = std::fread(&q, 1, sizeof(q), stdin);
        if (!n) return std::ferror(stdin) ? 4 : (std::fflush(stdout) ? 8 : 0);
        if (n != sizeof(q)) return 5;
        ComponentResponse response{};
        if (!run_component_case(base, q, response)) return 6;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const bool components = !std::wcscmp(argv[2], L"--component-nodes");
    if (!components && std::wcscmp(argv[2], L"--stdio")) return 1;
    const HMODULE image = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 3;
    if (components) {
        const int code = component_stdio(reinterpret_cast<BYTE*>(image));
        FreeLibrary(image);
        return code;
    }
    FpuImage host{};
    save_fpu(host);
    int code = 0;
    for (;;) {
        Request q;
        const size_t n = std::fread(&q, 1, sizeof(q), stdin);
        if (!n) { if (std::ferror(stdin)) code = 4; break; }
        if (n != sizeof(q)) { code = 5; break; }
        Response response{};
        if (!run_case(reinterpret_cast<BYTE*>(image), q, response)) { code = 6; break; }
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) { code = 7; break; }
    }
    if (std::fflush(stdout)) code = 8;
    restore_fpu(host);
    FreeLibrary(image);
    return code;
}
