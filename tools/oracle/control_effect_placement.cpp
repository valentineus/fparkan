// Standalone x86 fixture for Control.dll RVAs 0x3650, 0x3ea0 and 0x2800.
// Usage: control-effect-placement.exe <GOG root> --stdio|--type4|--type4-sequence
// Leaf requests/replies are 88/156 bytes. Type 4 requests/replies are 228/176.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <filesystem>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Input { Word matrix[16], scale[3], operation, mxcsr, mode; };
struct Output { Word matrix[16], status, tags; BYTE st[8][10]; Word mxcsr; };
static_assert(sizeof(Input) == 88 && sizeof(Output) == 156, "wire format");

static void* length_entry;
static void* scale_entry;
static void* type4_entry;
static Word* length_cell;
alignas(16) static BYTE host[512], initial[108], final_state[108];
static Word initial_csr, final_csr;

static void put16(BYTE* p, unsigned value) {
    p[0] = static_cast<BYTE>(value);
    p[1] = static_cast<BYTE>(value >> 8);
}
static unsigned get16(const BYTE* p) { return p[0] | (unsigned(p[1]) << 8); }

static bool prepare_state(Word mode, Word mxcsr) {
    if (mode > 2 || ((mxcsr & ~0x3fu) != 0x1f80 && (mxcsr & ~0x3fu) != 0x9f80)) return false;
    std::memset(initial, 0, sizeof(initial));
    put16(initial, 0x007f);
    put16(initial + 4, mode == 0 ? 0 : mode == 1 ? 0x3800 : 0x3020);
    put16(initial + 8, mode == 0 ? 0xffff : mode == 1 ? 0x3fff : 0x0fff);
    const BYTE one_half[10] = {0,0,0,0,0,0,0,0xc0,0xff,0x3f};
    const BYTE negative_two_quarters[10] = {0,0,0,0,0,0,0,0x90,0x00,0xc0};
    if (mode == 1) std::memcpy(initial + 28, one_half, 10);
    if (mode == 2) {
        std::memcpy(initial + 28, negative_two_quarters, 10);
        std::memcpy(initial + 38, one_half, 10);
    }
    initial_csr = mxcsr;
    return true;
}

static bool invoke(const Input& input, Output& output) {
    if (input.operation > 1 || !prepare_state(input.mode, input.mxcsr)) return false;
    struct Guarded { Word before[4], matrix[16], after[4]; };
    Guarded guarded;
    for (unsigned i = 0; i < 4; ++i) guarded.before[i] = 0xa51c0000 + i;
    std::memcpy(guarded.matrix, input.matrix, sizeof(guarded.matrix));
    for (unsigned i = 0; i < 4; ++i) guarded.after[i] = 0xa51c0014 + i;
    const Guarded original = guarded;
    const Input input_copy = input;
    Word* matrix = guarded.matrix;
    const Word* scale = input.scale;
    if (input.operation == 0) {
        __asm {
            fxsave host
            frstor initial
            ldmxcsr initial_csr
            mov ecx, matrix
            call dword ptr [length_entry]
            fnsave final_state
            stmxcsr final_csr
            fxrstor host
        }
    } else {
        __asm {
            fxsave host
            frstor initial
            ldmxcsr initial_csr
            mov ecx, matrix
            mov edx, scale
            call dword ptr [scale_entry]
            fnsave final_state
            stmxcsr final_csr
            fxrstor host
        }
    }
    if (std::memcmp(guarded.before, original.before, sizeof(guarded.before)) ||
        std::memcmp(guarded.after, original.after, sizeof(guarded.after)) ||
        std::memcmp(&input, &input_copy, sizeof(input))) return false;
    std::memcpy(output.matrix, guarded.matrix, sizeof(output.matrix));
    output.status = get16(final_state + 4);
    output.tags = get16(final_state + 8);
    std::memcpy(output.st, final_state + 28, sizeof(output.st));
    output.mxcsr = final_csr;
    return true;
}

struct Type4Input {
    Word row[25];
    Word cpt[3][9];
    Word scale[3];
    Word mxcsr, mode;
};
struct Type4Output {
    Word matrix[16];
    Word status, tags;
    BYTE st[8][10];
    Word mxcsr, cell;
    Word callbacks[4];
};
static_assert(sizeof(Type4Input) == 228 && sizeof(Type4Output) == 176);

struct Points {
    const Word* raw;
    Word component;
    Word node;
};
struct CallbackTrace {
    const Type4Input* input;
    void* effect;
    void* scene;
    Word sequence;
    bool valid;
    Word callback_ids[4];
    Word matrix[16];
};
static CallbackTrace* trace;
static constexpr Word library_token = 0x12345678;
static constexpr Word scene_token = 0x4a30123a;

static void record_callback(Word id) {
    if (trace->sequence >= 4) {
        trace->valid = false;
        return;
    }
    trace->callback_ids[trace->sequence++] = id;
}

static Word __stdcall load_effect(void* self, const char* archive, const char* name) {
    record_callback(0x10);
    const char* row = reinterpret_cast<const char*>(trace->input->row);
    trace->valid &= self == trace->effect && !std::memcmp(archive, row + 0x24, 32) &&
                    !std::memcmp(name, row + 0x44, 32);
    return library_token;
}

static Word __fastcall scene_reference(void* self, void*) {
    record_callback(0x24);
    trace->valid &= self == trace->scene;
    return scene_token;
}

static Word __stdcall create_effect(void* self, Word token, const Word* pair, Word selector) {
    record_callback(0x14);
    trace->valid &= self == trace->effect && token == library_token &&
                    pair[0] == scene_token && pair[1] == trace->input->cpt[0][2] &&
                    selector == trace->input->row[7];
    return 1;
}

static Word __stdcall receive_matrix(void* self, Word selector, Word mode, const Word* matrix) {
    record_callback(0x28);
    trace->valid &= self == trace->effect && selector == trace->input->row[7] && mode == 1;
    std::memcpy(trace->matrix, matrix, sizeof(trace->matrix));
    return 1;
}

static bool invoke_type4(const Type4Input& input, Type4Output& output) {
    if (input.row[0] || input.row[1] || input.row[2] || input.row[3] != 4 ||
        input.row[7] > 0xffff || input.mode > 2 ||
        ((input.mxcsr & ~0x3fu) != 0x1f80 && (input.mxcsr & ~0x3fu) != 0x9f80)) return false;
    const auto original_input = input;
    std::array<Points, 32> points{};
    for (unsigned i = 0; i < 3; ++i) {
        unsigned index = input.row[4 + i];
        if (index >= points.size()) return false;
        if (points[index].raw && std::memcmp(points[index].raw, input.cpt[i], sizeof(input.cpt[i]))) return false;
        points[index] = {input.cpt[i], 0, input.cpt[i][2]};
    }
    const auto original_points = points;
    std::array<Word, 26> group{};
    group[0] = 1;
    std::memcpy(group.data() + 1, input.row, sizeof(input.row));
    const auto original_group = group;
    const Word* groups[] = {group.data()};
    const Word group_keys[] = {0};
    const void* effect_vtable[11]{};
    const void* scene_vtable[10]{};
    effect_vtable[0x10 / 4] = reinterpret_cast<void*>(load_effect);
    effect_vtable[0x14 / 4] = reinterpret_cast<void*>(create_effect);
    effect_vtable[0x28 / 4] = reinterpret_cast<void*>(receive_matrix);
    scene_vtable[0x24 / 4] = reinterpret_cast<void*>(scene_reference);
    struct Object { const void** vtable; } effect{effect_vtable}, scene{scene_vtable};
    std::array<Word, 0x620 / 4> owner{};
    owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    owner[0x3c / 4] = reinterpret_cast<Word>(&effect);
    owner[0x58 / 4] = reinterpret_cast<Word>(points.data());
    owner[0x5c / 4] = static_cast<Word>(points.size());
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(group_keys);
    std::memcpy(owner.data() + 0x53c / 4, input.scale, sizeof(input.scale));
    owner[0x384 / 4] = 0x7f000000;
    const auto original_owner = owner;
    CallbackTrace capture{&input, &effect, &scene, 0, true, {}, {}};
    for (unsigned i = 0; i < 16; ++i) capture.matrix[i] = 0xa51c0004 + i;
    trace = &capture;
    if (!prepare_state(input.mode, input.mxcsr)) return false;
    Word* owner_address = owner.data();
    __asm {
        fxsave host
        frstor initial
        ldmxcsr initial_csr
        mov ecx, owner_address
        push 0
        call dword ptr [type4_entry]
        fnsave final_state
        stmxcsr final_csr
        fxrstor host
    }
    trace = nullptr;
    if (!capture.valid || capture.sequence != 4 ||
        std::memcmp(&input, &original_input, sizeof(input)) ||
        std::memcmp(points.data(), original_points.data(), sizeof(points)) || group != original_group ||
        owner[0x384 / 4] != 0) return false;
    owner[0x384 / 4] = original_owner[0x384 / 4];
    if (owner != original_owner) return false;
    std::memcpy(output.matrix, capture.matrix, sizeof(output.matrix));
    std::memcpy(output.callbacks, capture.callback_ids, sizeof(output.callbacks));
    output.status = get16(final_state + 4);
    output.tags = get16(final_state + 8);
    std::memcpy(output.st, final_state + 28, sizeof(output.st));
    output.mxcsr = final_csr;
    output.cell = *length_cell;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const bool leaf = !std::wcscmp(argv[2], L"--stdio");
    const bool sequence = !std::wcscmp(argv[2], L"--type4-sequence");
    const bool type4 = sequence || !std::wcscmp(argv[2], L"--type4");
    if (!leaf && !type4) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    if (!control) return 2;
    length_entry = control + 0x3650;
    scale_entry = control + 0x3ea0;
    type4_entry = control + 0x2800;
    if (type4) {
        auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
        auto word = [control](unsigned offset) { return *reinterpret_cast<Word*>(control + offset); };
        const auto* fast = reinterpret_cast<const Word*>(word(0x3b0a8));
        HMODULE fast_image = nullptr;
        if (!ngi || !fast || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                                  GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                                reinterpret_cast<LPCWSTR>(fast), &fast_image) ||
            reinterpret_cast<BYTE*>(fast_image) != ngi ||
            fast[0x34 / 4] != reinterpret_cast<Word>(ngi + 0x1d7b0) ||
            fast[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50)) return 5;
        if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88))
            reinterpret_cast<void (__cdecl*)()>(control + 0x3e40)();
        if (word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98))
            reinterpret_cast<void (__cdecl*)()>(control + 0x3e60)();
        if (word(0x41cd0) != 0x3f800000 || word(0x41d0c) != 0x3f800000)
            reinterpret_cast<void (__cdecl*)()>(control + 0x3cc0)();
        if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88) ||
            word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98)) return 5;
        for (unsigned i = 0; i < 16; ++i)
            if (word(0x41cd0 + 4 * i) != (i % 5 == 0 ? 0x3f800000u : 0u)) return 5;
        length_cell = reinterpret_cast<Word*>(ngi + 0x3722c);
    }
    const Word initial_length = type4 ? *length_cell : 0;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 3;
    while (true) {
        if (type4) {
            Type4Input input;
            const auto n = std::fread(&input, 1, sizeof(input), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(input)) return 3;
            if (!sequence) *length_cell = initial_length;
            Type4Output output;
            if (!invoke_type4(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 4;
        } else {
            Input input;
            const auto n = std::fread(&input, 1, sizeof(input), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(input)) return 3;
            Output output;
            if (!invoke(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 4;
        }
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 5 : 0;
}
