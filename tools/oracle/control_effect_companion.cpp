// Standalone 32-bit fixture for Control.dll RVA 0x4070. Build with MSVC /arch:SSE2.
// Usage: control-effect-companion.exe <GOG root> --stdio|--cross|--matrix
// Requests are 44 bytes for 0x4070/0x4350 and 72 bytes for 0x42d0.
// Each response is 160 little-endian bytes.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <string>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");

struct Input { Word axis[3], aim[3], position[3], mxcsr, mode; };
struct MatrixInput { Word words[16], mxcsr, mode; };
struct Output {
    Word matrix[16], status, tags;
    BYTE st[8][10];
    Word mxcsr, cell;
};
static_assert(sizeof(Input) == 44 && sizeof(MatrixInput) == 72 && sizeof(Output) == 160, "wire format");
static void* entry;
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
    // The FNSAVE image stores logical ST(0) first. The two values are -2.25 and 1.5.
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

struct Guarded { Word before[4], matrix[16], after[4]; };
static Guarded guarded_output() {
    Guarded guarded;
    for (unsigned i = 0; i < 4; ++i) guarded.before[i] = 0xa51c0000 + i;
    for (unsigned i = 0; i < 16; ++i) guarded.matrix[i] = 0xa51c0004 + i;
    for (unsigned i = 0; i < 4; ++i) guarded.after[i] = 0xa51c0014 + i;
    return guarded;
}
static bool finish(const Guarded& guarded, const Guarded& original, Output& output) {
    if (std::memcmp(guarded.before, original.before, sizeof(guarded.before)) ||
        std::memcmp(guarded.after, original.after, sizeof(guarded.after))) return false;
    std::memcpy(output.matrix, guarded.matrix, sizeof(output.matrix));
    output.status = get16(final_state + 4);
    output.tags = get16(final_state + 8);
    std::memcpy(output.st, final_state + 28, sizeof(output.st));
    output.mxcsr = final_csr;
    output.cell = *length_cell;
    return true;
}

static bool invoke(const Input& input, Output& output, bool cross) {
    if (!prepare_state(input.mode, input.mxcsr)) return false;
    Guarded guarded = guarded_output();
    const Guarded original = guarded;
    const Input input_copy = input;
    const Word* axis = input.axis;
    const Word* position = input.position;
    const Word* aim = input.aim;
    Word* matrix = guarded.matrix;
    if (cross) {
        __asm {
            fxsave host
            frstor initial
            ldmxcsr initial_csr
            mov ecx, matrix
            mov edx, axis
            push aim
            call dword ptr [entry]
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
            mov edx, axis
            push position
            push aim
            call dword ptr [entry]
            fnsave final_state
            stmxcsr final_csr
            fxrstor host
        }
    }
    return !std::memcmp(&input, &input_copy, sizeof(input)) && finish(guarded, original, output);
}

static bool invoke_matrix(const MatrixInput& input, Output& output) {
    if (!prepare_state(input.mode, input.mxcsr)) return false;
    Guarded guarded = guarded_output();
    const Guarded original = guarded;
    const MatrixInput input_copy = input;
    const Word* source = input.words;
    Word* matrix = guarded.matrix;
    __asm {
        fxsave host
        frstor initial
        ldmxcsr initial_csr
        mov esi, source
        add esi, 60
        mov ecx, 16
    push_word:
        push dword ptr [esi]
        sub esi, 4
        loop push_word
        mov ecx, matrix
        call dword ptr [entry]
        fnsave final_state
        stmxcsr final_csr
        fxrstor host
    }
    return !std::memcmp(&input, &input_copy, sizeof(input)) && finish(guarded, original, output);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const bool basis = !std::wcscmp(argv[2], L"--stdio");
    const bool cross = !std::wcscmp(argv[2], L"--cross");
    const bool matrix = !std::wcscmp(argv[2], L"--matrix");
    if (!basis && !cross && !matrix) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control || !ngi) return 3;
    auto word = [control](unsigned offset) { return *reinterpret_cast<Word*>(control + offset); };
    const auto* fast = reinterpret_cast<const Word*>(word(0x3b0a8));
    HMODULE fast_image = nullptr;
    if (!fast || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                      GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                    reinterpret_cast<LPCWSTR>(fast), &fast_image) ||
        reinterpret_cast<BYTE*>(fast_image) != ngi ||
        fast[0x34 / 4] != reinterpret_cast<Word>(ngi + 0x1d7b0) ||
        fast[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50) || word(0x3b18c) != 0) {
        std::fprintf(stderr, "unexpected FastProc or zero constant\n");
        return 4;
    }
    if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88))
        reinterpret_cast<void (__cdecl*)()>(control + 0x3e40)();
    if (word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98))
        reinterpret_cast<void (__cdecl*)()>(control + 0x3e60)();
    if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88) ||
        word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98)) return 5;
    entry = control + (basis ? 0x4070 : cross ? 0x4350 : 0x42d0);
    length_cell = reinterpret_cast<Word*>(ngi + 0x3722c);
    const Word initial_length = *length_cell;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 6;
    while (true) {
        *length_cell = initial_length;
        Output output;
        if (matrix) {
            MatrixInput input;
            const auto n = std::fread(&input, 1, sizeof(input), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(input)) return 6;
            if (!invoke_matrix(input, output)) return 7;
        } else {
            Input input;
            const auto n = std::fread(&input, 1, sizeof(input), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(input)) return 6;
            if (!invoke(input, output, cross)) return 7;
        }
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 8 : 0;
}
