// Build x86 with /std:c++20 /O2 /W4 /WX /MT /EHsc. The program reads
// 13-word requests from stdin and writes 9-word results to stdout.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Apply = void (__stdcall*)(void*, Word, const Word*);
using Reset = void (__thiscall*)(void*);
constexpr size_t request_words = 13, result_words = 9;

static bool run(Apply apply, Reset reset, Word& error_number,
                const std::array<Word, request_words>& p, std::array<Word, result_words>& result)
{
    // mode, tag, old[3], requested[3], accumulator, ready word, ec, f0, errno
    const Word mode = p[0], tag = p[1];
    if (mode > 1) return false;
    std::array<Word, 0x5c4/4> owner;
    std::array<Word, 0x128/4> device;
    owner.fill(0x578e2c2c);
    device.fill(0x3c7a2040);
    std::array<Word, 3> descriptor{tag, 0x12345678, 0x04000000};
    std::array<Word, 2> slots{0, reinterpret_cast<Word>(device.data())};
    const size_t at = tag == 4 ? 0x94/4 : 0x9c/4;
    for (size_t i = 0; i < 3; ++i) device[at+i] = p[2+i];
    device[0x48/4] = reinterpret_cast<Word>(descriptor.data());
    device[0x2c/4] = p[9];
    device[0xec/4] = p[10];
    device[0xf0/4] = p[11];
    owner[0x1ec/4] = p[8];
    owner[0x5bc/4] = reinterpret_cast<Word>(slots.data());
    auto expected_owner = owner;
    auto expected_device = device;
    const auto expected_descriptor = descriptor;
    const auto expected_slots = slots;

    alignas(16) BYTE saved[512];
    const uint16_t cw = 0x007f;
    uint16_t status, control;
    const Word saved_errno = error_number;
    error_number = p[12];
    __asm fxsave saved
    __asm fninit
    __asm fldcw cw
    if (mode == 0) apply(owner.data()+2, 1, p.data()+5);
    else reset(device.data());
    __asm fnstsw status
    __asm fnstcw control
    __asm fxrstor saved
    const Word final_errno = error_number;
    error_number = saved_errno;

    if (mode == 1 || tag == 1) {
        expected_device[0xec/4] = device[0xec/4];
        expected_device[0xf0/4] = device[0xf0/4];
    }
    if (mode == 0 && tag == 1) expected_owner[0x1ec/4] = owner[0x1ec/4];
    if (mode == 0 && (tag == 1 || tag == 4)) {
        for (size_t i = 0; i < 3; ++i) expected_device[at+i] = device[at+i];
        expected_device[0x2c/4] = (expected_device[0x2c/4] & 0xffffff00u) |
                                 (device[0x2c/4] & 0xffu);
    }
    if (owner != expected_owner || device != expected_device || descriptor != expected_descriptor ||
        slots != expected_slots || control != cw || (status & 0x3800u)) return false;
    result = {device[at], device[at+1], device[at+2], owner[0x1ec/4], device[0x2c/4],
              device[0xec/4], device[0xf0/4], final_errno,
              static_cast<Word>(status) | (static_cast<Word>(control) << 16)};
    return true;
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    auto* base = reinterpret_cast<BYTE*>(module);
    if (!*reinterpret_cast<const Word*>(base + 0x41390)) return 4;
    const auto apply = reinterpret_cast<Apply>(base + 0x2eb70);
    const auto reset = reinterpret_cast<Reset>(base + 0x28b90);
    auto& error_number = *reinterpret_cast<Word*>(base + 0x4957c);
    std::array<Word, request_words> input;
    std::array<Word, result_words> result;
    for (;;) {
        const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
        if (read == 0 && std::feof(stdin)) break;
        if (read != sizeof(input) || !run(apply, reset, error_number, input, result)) return 5;
        if (std::fwrite(result.data(), 1, sizeof(result), stdout) != sizeof(result)) return 6;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 7;
}
