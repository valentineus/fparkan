// Build with x86 MSVC /std:c++20 /O2 /W4 /WX /MT /EHsc.
// argv[1] selects limited or angle. argv[2] is the GOG Control.dll path.
// The two modes read 10 or 17 words and write 24 or 25 words per case.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Triple = std::array<Word, 3>;
using Track = std::array<Word, 5>;
using Limit = void (__thiscall*)(void*, Word, Word, Word);

// FSAVE's protected-mode image contains the logical register order, including
// the payloads of empty registers. Initialize those payloads before each call.
static void initialize(Word seed_flag, Word seed, Word mxcsr)
{
    const uint16_t cw = 0x007f;
    __asm {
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
        ldmxcsr mxcsr
    }
    if (seed_flag) {
        __asm fld dword ptr [seed]
    }
}

static void unpack(const BYTE* image, Word* result)
{
    uint16_t cw, sw, tags;
    std::memcpy(&cw, image, 2);
    std::memcpy(&sw, image + 4, 2);
    std::memcpy(&tags, image + 8, 2);
    result[0] = Word(sw) | (Word(cw) << 16);
    result[1] = tags;
    std::memcpy(result + 2, image + 28, 80);
}

static bool limited(Limit function, const std::array<Word, 10>& input,
                    std::array<Word, 24>& result)
{
    const auto [current, previous, old_target, target, seconds, rate, flags, wrap, seed_flag, seed] = input;
    if (seed_flag > 1) return false;
    std::array<Track, 2> rows{{{0, 0x3f200000, 0x3f300000, 0x3f400000, 0x18833900},
                               {1, current, previous, old_target, wrap}}};
    std::array<Word, 9> authored{10, 0x40e00000, 0x41300000, 0x3f000000, 2, 3, rate, 0x40c8f5c3, 0};
    std::array<Track, 2> bindings{{{0, 0, 0, 0, 0},
                                    {reinterpret_cast<Word>(authored.data()), 10, 2, 3, flags}}};
    std::array<Word, 2> table{0x11223344, reinterpret_cast<Word>(bindings.data())};
    std::array<Word, 0xf4 / 4> device;
    device.fill(0x613b54b7);
    device[0x1c / 4] = reinterpret_cast<Word>(rows.data());
    device[0x20 / 4] = static_cast<Word>(rows.size());
    device[0x28 / 4] = reinterpret_cast<Word>(table.data());
    auto expected_rows = rows;
    const auto expected_device = device;
    const auto expected_authored = authored;
    const auto expected_bindings = bindings;
    const auto expected_table = table;
    alignas(16) BYTE saved[512], state[108];
    __asm fxsave saved
    initialize(seed_flag, seed, 0x1f80);
    function(device.data(), 1, target, seconds);
    __asm fnsave state
    __asm fxrstor saved
    result[0] = rows[1][2];
    result[1] = rows[1][3];
    unpack(state, result.data() + 2);
    expected_rows[1][2] = result[0];
    expected_rows[1][3] = result[1];
    return rows == expected_rows && device == expected_device && authored == expected_authored
        && bindings == expected_bindings && table == expected_table && (result[2] >> 16) == 0x007f;
}

static bool angle(void* function, Word& scratch, Word& errno_word,
                  const std::array<Word, 17>& input, std::array<Word, 25>& result)
{
    Triple normal{input[0], input[1], input[2]}, origin{input[3], input[4], input[5]};
    Triple from{input[6], input[7], input[8]}, to{input[9], input[10], input[11]};
    const auto original_normal = normal, original_origin = origin, original_from = from, original_to = to;
    const auto seed_flag = input[12], seed = input[13], mxcsr = input[14];
    if (seed_flag > 1 || ((mxcsr & ~0x3fu) != 0x1f80 && (mxcsr & ~0x3fu) != 0x9f80)) return false;
    const Word saved_scratch = scratch, saved_errno = errno_word;
    scratch = input[16];
    errno_word = input[15];
    const Word* p_normal = normal.data();
    const Word* p_origin = origin.data();
    const Word* p_from = from.data();
    const Word* p_to = to.data();
    alignas(16) BYTE saved[512], state[108];
    Word final_mxcsr;
    __asm fxsave saved
    initialize(seed_flag, seed, mxcsr);
    __asm {
        mov ecx, p_normal
        mov edx, p_origin
        push p_to
        push p_from
        call function
        stmxcsr final_mxcsr
        fnsave state
        fxrstor saved
    }
    unpack(state, result.data());
    result[22] = final_mxcsr;
    result[23] = errno_word;
    result[24] = scratch;
    scratch = saved_scratch;
    errno_word = saved_errno;
    return normal == original_normal && origin == original_origin && from == original_from && to == original_to
        && (result[0] >> 16) == 0x007f && (result[0] & 0x3800) == (seed_flag ? 0x3000u : 0x3800u);
}

template<size_t In, size_t Out, typename Function>
static int packets(Function run)
{
    std::array<Word, In> input;
    std::array<Word, Out> output;
    for (;;) {
        const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(input) || !run(input, output)) return 5;
        if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 3 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[2], GogCameraImage::control);
    if (!module) return 3;
    auto* control = reinterpret_cast<BYTE*>(module);
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi) return 4;
    const auto* fast = *reinterpret_cast<BYTE* const* const*>(control + 0x3b0a8);
    if (fast[0x34 / 4] != ngi + 0x1d7b0) return 4;
    int status = 2;
    if (std::wcscmp(argv[1], L"limited") == 0) {
        const auto function = reinterpret_cast<Limit>(control + 0x289f0);
        status = packets<10, 24>([&](const auto& input, auto& output) { return limited(function, input, output); });
    } else if (std::wcscmp(argv[1], L"angle") == 0) {
        auto& scratch = *reinterpret_cast<Word*>(ngi + 0x3722c);
        auto& errno_word = *reinterpret_cast<Word*>(control + 0x4957c);
        status = packets<17, 25>([&](const auto& input, auto& output) {
            return angle(control + 0x26e20, scratch, errno_word, input, output);
        });
    }
    FreeLibrary(module);
    return status;
}
