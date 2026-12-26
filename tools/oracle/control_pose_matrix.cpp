// Control.dll 0x15f20 and Ngi32.dll 0x1cef0. Build with x86 MSVC /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Binary stdin: 28 words per request. Binary stdout: 42 words per reply.
#include "gog_camera.h"

#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Input = std::array<Word, 28>;
using Output = std::array<Word, 42>;
using Pose = void (__thiscall*)(const void*, Word*);
using ToLocal = void (__fastcall*)(const Word*, Word*);

static void initialize(Word mxcsr, Word seeded, Word seed) {
    const uint16_t cw = 0x007f;
    __asm ldmxcsr mxcsr
    __asm fninit
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fninit
    __asm fldcw cw
    if (seeded) { __asm fld dword ptr [seed] }
}

static void collect(const BYTE* image, Output& out, Word mxcsr) {
    uint16_t cw, sw, tags;
    std::memcpy(&cw, image, 2);
    std::memcpy(&sw, image + 4, 2);
    std::memcpy(&tags, image + 8, 2);
    out[19] = (Word(cw) << 16) | sw;
    out[20] = tags;
    std::memcpy(out.data() + 21, image + 28, 80);
    out[41] = mxcsr;
}

static bool run(Pose pose, ToLocal local, const Input& p, Output& out) {
    const Word op = p[0];
    if (op > 2 || (p[1] != 0 && p[1] != 8) ||
        (p[2] & ~0xe03fu) != 0x1f80 || p[3] > 1) return false;

    constexpr Word canary = 0x5dabcdf9;
    alignas(16) std::array<Word, 0x2a4 / 4 + 8> owner_memory;
    alignas(16) std::array<Word, 24> matrix_memory;
    std::array<Word, 11> point_memory;
    owner_memory.fill(canary);
    matrix_memory.fill(canary);
    point_memory.fill(canary);
    auto* owner = owner_memory.data() + 4 + p[1] / 4;
    auto* matrix = matrix_memory.data() + 4;
    auto* point = point_memory.data() + 4;
    std::copy_n(p.data() + 5, 4, owner + 0x244 / 4);
    std::copy_n(p.data() + 9, 16, owner + 0x264 / 4);
    std::copy_n(p.data() + 25, 3, point);
    if (op == 2) std::copy_n(p.data() + 9, 16, matrix);
    const auto owner_before = owner_memory;

    alignas(16) BYTE saved[512], state[108];
    Word mxcsr;
    __asm fxsave saved
    initialize(p[2], p[3], p[4]);
    if (op != 2) pose(owner + 0x1b4 / 4, matrix);
    if (op != 0) local(matrix, point);
    __asm stmxcsr mxcsr
    __asm fnsave state
    __asm fxrstor saved
    collect(state, out, mxcsr);
    std::copy_n(matrix, 16, out.data());
    std::copy_n(point, 3, out.data() + 16);

    std::array<Word, 24> expected_matrix;
    std::array<Word, 11> expected_point;
    expected_matrix.fill(canary);
    expected_point.fill(canary);
    std::copy_n(op == 2 ? p.data() + 9 : matrix, 16, expected_matrix.data() + 4);
    std::copy_n(op == 0 ? p.data() + 25 : point, 3, expected_point.data() + 4);
    return owner_memory == owner_before && matrix_memory == expected_matrix &&
           point_memory == expected_point && (out[19] >> 16) == 0x007f;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto control = load_gog_camera_image(argv[1], GogCameraImage::control);
    const auto ngi = GetModuleHandleW(L"Ngi32.dll");
    if (!control || !ngi) return 3;
    const auto control_base = reinterpret_cast<Word>(control);
    const auto ngi_base = reinterpret_cast<Word>(ngi);
    const auto* slots = *reinterpret_cast<const Word* const*>(control_base + 0x3b0a8);
    if (slots[0x10 / 4] != ngi_base + 0x1c540 || slots[0x3c / 4] != ngi_base + 0x17d70 ||
        slots[0x84 / 4] != ngi_base + 0x1cef0) return 4;

    const auto pose = reinterpret_cast<Pose>(control_base + 0x15f20);
    const auto local = reinterpret_cast<ToLocal>(slots[0x84 / 4]);
    for (;;) {
        Input input;
        const size_t count = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        Output output{};
        if (count != sizeof(input) || !run(pose, local, input, output)) return 5;
        if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}
