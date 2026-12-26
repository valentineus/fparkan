// Build with the x86 MSVC tools and /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Input is 22 little-endian words. Output is 38 words, including the full
// FNSAVE register image. The clock is the real World3D WinMM import.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using ProcessFrame = void (__stdcall*)(void*);
using ReadClock = DWORD (WINAPI*)();
using Input = std::array<Word, 22>;
using Result = std::array<Word, 38>;

struct X87Image {
    Word control, status, tags, pointers[4];
    BYTE registers[8][10];
};
static_assert(sizeof(X87Image) == 108);

static Word& cell(BYTE* world, Word offset)
{
    return *reinterpret_cast<Word*>(world + offset);
}

static bool run(BYTE* world, ProcessFrame process, ReadClock clock,
                const Input& input, Result& result)
{
    // Active, mouse state, raw XYZ, last time, pending XYZ, committed XYZ,
    // publication and motion flags, history XY, visible XY, sensitivity,
    // desired elapsed time, optional x87 seed, seed value.
    if (input[20] > 1) return false;
    std::array<Word, 0x8834 / 4> manager{};
    manager[0x10 / 4] = cell(world, 0xa5968);
    manager[0x14 / 4] = 0;
    const auto original_manager = manager;
    const auto original_input = input;
    constexpr uint16_t cw = 0x007f;
    for (unsigned attempt = 0; attempt < 64; ++attempt) {
        cell(world, 0x23500) = input[0];
        cell(world, 0x79520c) = input[1];
        for (Word i = 0; i < 3; ++i) {
            cell(world, 0x7951d4 + 4 * i) = input[2 + i];
            cell(world, 0x795258 + 4 * i) = input[6 + i];
            cell(world, 0x79524c + 4 * i) = input[9 + i];
        }
        cell(world, 0x23528) = input[12];
        cell(world, 0x795248) = input[13];
        for (Word i = 0; i < 2; ++i) {
            cell(world, 0x795224 + 4 * i) = input[14 + i];
            cell(world, 0x79521c + 4 * i) = input[16 + i];
        }
        cell(world, 0x234d0) = input[18];

        alignas(16) BYTE saved[512];
        X87Image image{};
        const Word seed = input[21];
        __asm fxsave saved
        // FNINIT leaves physical register contents intact. Clear them first
        // so the empty-register bytes are reproducible as well.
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
        if (input[20]) {
            __asm fld dword ptr [seed]
        }

        const Word prior = clock() - input[19];
        cell(world, 0x795268) = prior;
        process(manager.data());
        __asm fnsave image
        __asm fxrstor saved

        const Word native_last = cell(world, 0x795268);
        const Word elapsed = input[0] ? native_last - prior : 0;
        if (input[0] && elapsed != input[19]) continue;
        if (!input[0] && native_last != prior) return false;
        if (manager != original_manager || input != original_input
            || cell(world, 0x23500) != input[0]
            || cell(world, 0x234d0) != input[18]
            || (image.control & 0xffff) != cw) return false;
        for (Word i = 0; i < 3; ++i) {
            if (cell(world, 0x7951d4 + 4 * i) != input[2 + i]) return false;
        }

        result[0] = elapsed;
        result[1] = cell(world, 0x79520c);
        result[2] = input[0] ? input[5] + elapsed : input[5];
        for (Word i = 0; i < 3; ++i) {
            result[3 + i] = cell(world, 0x795258 + 4 * i);
            result[6 + i] = cell(world, 0x79524c + 4 * i);
        }
        result[9] = cell(world, 0x23528);
        result[10] = cell(world, 0x795248);
        for (Word i = 0; i < 2; ++i) {
            result[11 + i] = cell(world, 0x795224 + 4 * i);
            result[13 + i] = cell(world, 0x79521c + 4 * i);
        }
        result[15] = image.control & 0xffff;
        result[16] = image.status & 0xffff;
        result[17] = image.tags & 0xffff;
        std::memcpy(result.data() + 18, image.registers, sizeof(image.registers));
        return true;
    }
    std::fprintf(stderr, "World3D timeGetTime did not reproduce elapsed %u\n", input[19]);
    return false;
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0
        || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto control = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!control) return 3;
    auto* world = reinterpret_cast<BYTE*>(GetModuleHandleW(L"World3D.dll"));
    if (!world) return 4;
    const auto process = reinterpret_cast<ProcessFrame>(world + 0xf100);
    const auto clock = *reinterpret_cast<const ReadClock*>(world + 0x2017c);
    if (!clock) return 4;

    // Disable the later table and event dispatch while calling the real F100.
    constexpr Word offsets[] = {0xa5968, 0xa596c, 0xa9d70, 0xabf74, 0x795214};
    std::array<Word, std::size(offsets)> saved{};
    for (size_t i = 0; i < saved.size(); ++i) {
        saved[i] = cell(world, offsets[i]);
        cell(world, offsets[i]) = 0;
    }
    constexpr Word mutable_offsets[] = {
        0x23500, 0x23528, 0x234d0, 0x7951d4, 0x7951d8, 0x7951dc,
        0x79520c, 0x79521c, 0x795220, 0x795224, 0x795228, 0x795248,
        0x79524c, 0x795250, 0x795254, 0x795258, 0x79525c, 0x795260, 0x795268,
    };
    std::array<Word, std::size(mutable_offsets)> old{};
    for (size_t i = 0; i < old.size(); ++i) old[i] = cell(world, mutable_offsets[i]);
    Input input;
    Result result;
    int code = 0;
    for (;;) {
        const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
        if (read == 0 && std::feof(stdin)) break;
        if (read != sizeof(input) || !run(world, process, clock, input, result)) {
            code = 5;
            break;
        }
        if (std::fwrite(result.data(), 1, sizeof(result), stdout) != sizeof(result)) {
            code = 6;
            break;
        }
    }
    for (size_t i = 0; i < old.size(); ++i) cell(world, mutable_offsets[i]) = old[i];
    for (size_t i = 0; i < saved.size(); ++i) cell(world, offsets[i]) = saved[i];
    FreeLibrary(control);
    return code ? code : (std::fflush(stdout) == 0 ? 0 : 7);
}
