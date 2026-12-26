// Control.dll RVA 0x1b4f0 with the initialized Ngi32 dispatch table.
// Run from the repository root in an x86 Native Tools command prompt.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\control_points.cpp /Fe:target\tmp\control-points.exe /Fo:target\tmp\control-points.obj
// target\tmp\control-points.exe "%FPARKAN_GOG_ROOT%\Control.dll"

#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using Triple = std::array<Word, 3>;
using Matrix = std::array<Word, 16>;
static_assert(sizeof(void*) == 4, "x86 only");
static_assert(sizeof(FLOATING_SAVE_AREA) == 112);

struct Point {
    Word node;
    Triple position, direction;
};
struct MeshProvider {
    void** table;
    BYTE* memory;
    Word matrix;
    bool returns_matrix;
    bool changes_matrix;
    Word calls, node, mode;
    unsigned short sw;
};

constexpr Word no_output = 0xffffffff;
constexpr Word one = 0x3f800000;
constexpr Word half = 0x3f000000;
constexpr Point ltw_center{11, {0, 0, 0}, {0, 0, one}};
constexpr Point ltw_target{8, {0, half, 0}, {0, one, 0}};
constexpr Point mtw_center{8, {0x80000000, 0, 0}, {0, 0, one}};
constexpr Point mtw_target{7, {0, half, 0}, {0, one, 0}};

// Independently captured GOG camera matrices, used as mesh callback inputs.
// These matrices were not captured at the LTW-3 or MTW-5 mesh nodes.
constexpr Matrix cockpit_local{
    0x00000000, 0xbf7fff9b, 0x00000000, 0xb065f340,
    0x3f714dc8, 0x00000000, 0xbeaac770, 0x3e40d100,
    0x3eaac7b3, 0x00000000, 0x3f714d69, 0x3f4c7e10,
    0, 0, 0, one,
};
constexpr Matrix bunker_world{
    0xb31dfa16, 0xbf800000, 0xb2cadf23, 0x44240fc6,
    0x3f576aa4, 0xb33bbd2e, 0x3f0a5141, 0x447d6d8f,
    0xbf0a5141, 0x00000000, 0x3f576aa4, 0x43108be0,
    0, 0, 0, one,
};
constexpr Matrix cancellation{
    one, 0, 0, 0x41a00000, 0, one, 0, 0x41f00000,
    0x4c800000, half, 0xcc800000, 0x3e800000, 0, 0, 0, one,
};

static void __stdcall query_matrix(MeshProvider* self, Word node, Word mode, const BYTE** out) {
    ++self->calls;
    self->node = node;
    self->mode = mode;
    unsigned short sw;
    __asm fnstsw sw
    self->sw = sw;
    if (self->changes_matrix) {
        constexpr Word updated = 0x40b00000;
        std::memcpy(self->memory + self->matrix + 0x0c, &updated, sizeof(updated));
    }
    if (self->returns_matrix)
        *out = self->memory + self->matrix;
}

using EvaluatePoint = void (__thiscall*)(void*, Word, Word, BYTE*, BYTE*);

template<class T>
static void print_words(const char* name, const T& words) {
    std::printf(" %s=", name);
    const char* separator = "";
    for (Word word : words) {
        std::printf("%s%08x", separator, word);
        separator = ",";
    }
}

static void print_bytes(const char* name, const BYTE* bytes, size_t count) {
    std::printf(" %s=", name);
    for (size_t i = 0; i < count; ++i) std::printf("%02x", static_cast<unsigned>(bytes[i]));
}

struct Case {
    const char* label;
    Point cpt;
    Matrix matrix;
    Triple scale;
    Word mode, matrix_offset, position, direction, probe_depth;
    bool returns_matrix = true, changes_matrix = false;
};

static void run(EvaluatePoint entry, const Case& vector) {
    struct Row { const void* type; Word spare, node; };
    Word type[9] = {};
    std::memcpy(type + 3, vector.cpt.position.data(), sizeof(Triple));
    std::memcpy(type + 6, vector.cpt.direction.data(), sizeof(Triple));
    const Row rows[] = {{nullptr, 0, 901}, {type, 0, vector.cpt.node}, {nullptr, 0, 903}};
    alignas(16) BYTE memory[112];
    std::memset(memory, 0xa5, sizeof(memory));
    std::memcpy(memory + vector.matrix_offset, vector.matrix.data(), sizeof(vector.matrix));
    void* table[5] = {};
    table[4] = reinterpret_cast<void*>(query_matrix);
    MeshProvider mesh{table, memory, vector.matrix_offset, vector.returns_matrix,
                      vector.changes_matrix, 0, 0, 0, 0};
    Word owner[0x548 / 4]{};
    owner[0x20 / 4] = reinterpret_cast<Word>(&mesh);
    owner[0x58 / 4] = reinterpret_cast<Word>(rows);
    std::memcpy(owner + 0x53c / 4, vector.scale.data(), sizeof(vector.scale));

    std::printf("%s cpt=1 node=%u mode=%08x matrix=%u pos=%08x dir=%08x depth=%u reply=%d mutate=%d",
                vector.label, vector.cpt.node, vector.mode, vector.matrix_offset,
                vector.position, vector.direction, vector.probe_depth,
                int(vector.returns_matrix), int(vector.changes_matrix));
    print_words("cpt_pos", vector.cpt.position);
    print_words("cpt_dir", vector.cpt.direction);
    print_words("scale", vector.scale);
    print_bytes("before", memory, sizeof(memory));

    Word csr = 0x1f80;
    const Word depth = vector.probe_depth;
    alignas(16) BYTE host[512];
    alignas(16) FLOATING_SAVE_AREA start{}, result{};
    start.ControlWord = 0x007f;
    start.TagWord = 0xffff;
    auto* position = vector.position == no_output ? nullptr : memory + vector.position;
    auto* direction = vector.direction == no_output ? nullptr : memory + vector.direction;
    __asm {
        fxsave host
        frstor start
        ldmxcsr csr
        mov eax, depth
        test eax, eax
        jz ready
    seed_stack:
        fld1
        dec eax
        jnz seed_stack
    ready:
    }
    entry(owner, 1, vector.mode, position, direction);
    __asm {
        stmxcsr csr
        fnsave result
        fxrstor host
    }

    std::printf(" calls=%u asked_node=%u asked_mode=%08x lookup_sw=%04x sw=%04x tw=%04x csr=%08x",
                mesh.calls, mesh.node, mesh.mode, unsigned(mesh.sw),
                result.StatusWord & 0xffff, result.TagWord & 0xffff, csr);
    print_bytes("after", memory, sizeof(memory));
    print_bytes("st", result.RegisterArea, sizeof(result.RegisterArea));
    std::puts("");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    const auto ngi = GetModuleHandleW(L"Ngi32.dll");
    if (!module || !ngi) return 2;
    auto* image = reinterpret_cast<BYTE*>(module);
    auto* ngi_image = reinterpret_cast<BYTE*>(ngi);
    const auto* fast = *reinterpret_cast<Word**>(image + 0x3b0a8);
    if (!fast || fast[0x18 / 4] != reinterpret_cast<Word>(ngi_image + 0x23fc0) ||
        fast[0x1c / 4] != reinterpret_cast<Word>(ngi_image + 0x240a0)) return 3;
    const auto entry = reinterpret_cast<EvaluatePoint>(image + 0x1b4f0);
    constexpr Triple unit_scale{one, one, one};
    constexpr Point dense{23, {one, one, one}, {one, one, one}};
    constexpr Point nan{44, {0x7fc12345, 0x7fa11234, 0},
                            {0x7fc12345, 0x7fa11234, 0x80000000}};
    const Case cases[] = {
        {"ltw_center", ltw_center, cockpit_local, unit_scale, 0, 16, 80, 96, 0},
        {"ltw_target", ltw_target, cockpit_local, unit_scale, 0, 16, no_output, 96, 0},
        {"mtw_center", mtw_center, bunker_world, unit_scale, 0, 16, 80, 96, 0},
        {"mtw_target", mtw_target, bunker_world, unit_scale, 0, 16, no_output, 96, 0},
        {"nonzero_mode", dense, cancellation, unit_scale, 2, 16, 80, 96, 1},
        {"unstored_pose", dense, cancellation, unit_scale, 1, 16, 80, 96, 0},
        {"callback_only", nan, cancellation, {0xffc56789, 0x7fc67890, one},
         0, 16, no_output, no_output, 1, false},
        {"local_outputs_null", nan, cancellation, {0xffc56789, 0x7fc67890, one},
         1, 16, no_output, no_output, 1, false},
        {"local_distinct_nan", nan, cancellation, {0xffc56789, 0x7fc67890, one},
         1, 16, 80, 96, 0},
        {"position_overwrites_matrix", dense, cancellation, unit_scale,
         0, 16, 16, 96, 0},
        {"direction_overwrites_matrix", dense, cancellation, unit_scale,
         0, 16, 80, 16, 0},
        {"overlapping_outputs", dense, cancellation, unit_scale, 0, 17, 83, 88, 1},
        {"reloaded_matrix_with_pos_only", dense, cancellation, unit_scale,
         0, 16, 80, no_output, 0, true, true},
        {"occupied_stack", dense, cancellation, unit_scale,
         0, 16, 80, no_output, 2},
        {"local_shared_output", ltw_target, cancellation, unit_scale,
         1, 16, 80, 80, 0},
    };
    for (const auto& vector : cases) run(entry, vector);
    return 0;
}
