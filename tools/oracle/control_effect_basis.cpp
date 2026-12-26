// Standalone 32-bit fixture for Control.dll RVA 0x3ef0. Build with MSVC /arch:SSE2.
// Usage: control_effect_basis.exe <GOG root> --stdio
// Each input is 32 little-endian bytes, each output is 156 bytes.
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

struct Input { Word axis[3], position[3], mxcsr, mode; };
struct Output {
    Word matrix[16], status, tags;
    BYTE st[8][10];
    Word mxcsr;
};
static_assert(sizeof(Input) == 32 && sizeof(Output) == 156, "wire format");
static void* entry;
alignas(16) static BYTE host[512], initial[108], final_state[108];
static Word initial_csr, final_csr;

static void put16(BYTE* p, unsigned value) {
    p[0] = static_cast<BYTE>(value);
    p[1] = static_cast<BYTE>(value >> 8);
}
static unsigned get16(const BYTE* p) { return p[0] | (unsigned(p[1]) << 8); }

static bool invoke(const Input& input, Output& output) {
    if (input.mode > 2 || ((input.mxcsr & ~0x3fu) != 0x1f80 &&
                           (input.mxcsr & ~0x3fu) != 0x9f80)) return false;
    struct Guarded { Word before[4], matrix[16], after[4]; };
    Guarded guarded;
    for (unsigned i = 0; i < 4; ++i) guarded.before[i] = 0xa51c0000 + i;
    for (unsigned i = 0; i < 16; ++i) guarded.matrix[i] = 0xa51c0004 + i;
    for (unsigned i = 0; i < 4; ++i) guarded.after[i] = 0xa51c0014 + i;
    const Guarded original = guarded;
    const Input input_copy = input;
    std::memset(initial, 0, sizeof(initial));
    put16(initial, 0x007f);
    put16(initial + 4, input.mode == 0 ? 0 : input.mode == 1 ? 0x3800 : 0x3020);
    put16(initial + 8, input.mode == 0 ? 0xffff : input.mode == 1 ? 0x3fff : 0x0fff);
    // The FNSAVE image stores logical ST(0) first. The two values are -2.25 and 1.5.
    const BYTE one_half[10] = {0,0,0,0,0,0,0,0xc0,0xff,0x3f};
    const BYTE negative_two_quarters[10] = {0,0,0,0,0,0,0,0x90,0x00,0xc0};
    if (input.mode == 1) std::memcpy(initial + 28, one_half, 10);
    if (input.mode == 2) {
        std::memcpy(initial + 28, negative_two_quarters, 10);
        std::memcpy(initial + 38, one_half, 10);
    }
    initial_csr = input.mxcsr;
    const Word* axis = input.axis;
    const Word* position = input.position;
    Word* matrix = guarded.matrix;
    __asm {
        fxsave host
        frstor initial
        ldmxcsr initial_csr
        mov ecx, matrix
        mov edx, axis
        push position
        call dword ptr [entry]
        fnsave final_state
        stmxcsr final_csr
        fxrstor host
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

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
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
        fast[0x34 / 4] != reinterpret_cast<Word>(ngi + 0x1d7b0) || word(0x3b18c) != 0) {
        std::fprintf(stderr, "unexpected FastProc or zero constant\n");
        return 4;
    }
    if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88))
        reinterpret_cast<void (__cdecl*)()>(control + 0x3e40)();
    if (word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98))
        reinterpret_cast<void (__cdecl*)()>(control + 0x3e60)();
    if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88) ||
        word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98)) return 5;
    entry = control + 0x3ef0;
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    Input input;
    while (true) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input)) return 6;
        Output output;
        if (!invoke(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 8 : 0;
}
