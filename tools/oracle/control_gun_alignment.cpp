// Build in an x86 MSVC prompt with /std:c++20 /O2 /W4 /WX /MT /EHsc.
// On stdin, 24 binary32/integer words per case. On stdout, 33 result words.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Adjust = BYTE (__thiscall*)(void*, Word, const Word*, Word, Word, Word, Word, Word);
using Record = std::array<Word, 5>;
using Input = std::array<Word, 24>;
using Result = std::array<Word, 33>;

static bool run(Adjust adjust, Word& scratch, Word& errno_word, const Input& input, Result& result)
{
    // Clock, child track, parent target/flags, child authored row, vector,
    // tracking/axis scale/gravity/velocity/weight, MXCSR/scratch/errno.
    const auto [start, end, inverse, current, previous, target, wrap, parent_target, parent_flags,
                initial, rate, span, child_flags, x, y, z, tracking, axis_scale, gravity, velocity,
                weight, mxcsr, scratch_seed, errno_seed] = input;
    if (tracking > 1 || ((mxcsr & ~0x3fu) != 0x1f80 && (mxcsr & ~0x3fu) != 0x9f80)) return false;

    std::array<Word, 3> displacement{x, y, z};
    std::array<Word, 9> authored{10, 0x40e00000, 0x41300000, initial,
                                 0xffffffff, 3, rate, span, child_flags};
    std::array<Record, 3> bindings{{{0, 1, 0, 0, 0}, {0, 7, 0, 0, parent_flags},
                                   {reinterpret_cast<Word>(authored.data()), 10, 0, 3, child_flags}}};
    std::array<Word, 2> table{0xa15a0000, reinterpret_cast<Word>(bindings.data())};
    std::array<Record, 3> rows{{{0, 0x3f000000, 0x3f5a0000, 0x3f500000, 0x11452301},
                               {1, 0x3f400000, 0x3f100000, parent_target, 0xfdb53000},
                               {2, current, previous, target, wrap}}};
    std::array<Word, 0xf4 / 4> device;
    device.fill(0x613b54b7);
    device[0x0c / 4] = start;
    device[0x10 / 4] = end;
    device[0x14 / 4] = inverse;
    device[0x1c / 4] = reinterpret_cast<Word>(rows.data());
    device[0x20 / 4] = static_cast<Word>(rows.size());
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());

    auto expected_device = device;
    auto expected_rows = rows;
    const auto expected_bindings = bindings;
    const auto expected_table = table;
    const auto expected_authored = authored;
    const auto expected_displacement = displacement;
    const Word saved_scratch = scratch;
    const Word saved_errno = errno_word;
    scratch = scratch_seed;
    errno_word = errno_seed;

    alignas(16) BYTE saved[512];
    // FNINIT alone leaves the physical register bytes from the previous case.
    Word fp[27] = {0x007f, 0, 0xffff};
    const Word mxcsr_seed = mxcsr;
    Word final_mxcsr;
    __asm fxsave saved
    __asm frstor fp
    __asm ldmxcsr mxcsr_seed
    const BYTE return_byte = adjust(device.data(), 2, displacement.data(), tracking,
                                    axis_scale, gravity, velocity, weight);
    __asm fnsave fp
    __asm stmxcsr final_mxcsr
    __asm fxrstor saved

    result = {return_byte, device[0x0c / 4], device[0x10 / 4], device[0x14 / 4],
              rows[2][1], rows[2][2], rows[2][3], rows[2][4],
              (fp[1] & 0xffff) | (fp[0] << 16), final_mxcsr, scratch, errno_word,
              fp[2] & 0xffff};
    std::memcpy(result.data() + 13, fp + 7, 80);
    scratch = saved_scratch;
    errno_word = saved_errno;
    expected_device[0x10 / 4] = device[0x10 / 4];
    for (size_t word = 1; word <= 3; ++word) expected_rows[2][word] = rows[2][word];
    return device == expected_device && rows == expected_rows && table == expected_table
        && bindings == expected_bindings && authored == expected_authored
        && displacement == expected_displacement && (fp[0] & 0xffffu) == 0x007f
        && (fp[1] & 0x3800u) == 0 && (fp[2] & 0xffffu) == 0xffff;
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    auto* control = reinterpret_cast<BYTE*>(module);
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi) return 4;
    const auto* fast = *reinterpret_cast<BYTE* const* const*>(control + 0x3b0a8);
    if (fast[0x28 / 4] != ngi + 0x1d690 || fast[0x34 / 4] != ngi + 0x1d7b0) return 4;

    const auto adjust = reinterpret_cast<Adjust>(control + 0x28200);
    auto& scratch = *reinterpret_cast<Word*>(ngi + 0x3722c);
    auto& errno_word = *reinterpret_cast<Word*>(control + 0x4957c);
    Input input;
    Result result;
    for (;;) {
        const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
        if (read == 0 && std::feof(stdin)) break;
        if (read != sizeof(input) || !run(adjust, scratch, errno_word, input, result)) return 5;
        if (std::fwrite(result.data(), 1, sizeof(result), stdout) != sizeof(result)) return 6;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 7;
}
