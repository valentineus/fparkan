// Build with x86 MSVC /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Value mode reads 33 words and writes 23 words per case on binary stdio.
// Phase mode reads 90 words and writes 118 words, including the x87 image,
// six physical devices and up to eight ordered Control callbacks.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Value = void (__cdecl*)(void*, Word, void*);
using Dispatch = void (__stdcall*)(void*, void*);
using Input = std::array<Word, 33>;
using Output = std::array<Word, 23>;

static void initialize(Word seeded, Word seed)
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
    }
    if (seeded) {
        __asm fld dword ptr [seed]
    }
}

static void put(BYTE* memory, size_t offset, Word value)
{
    std::memcpy(memory + offset, &value, sizeof(value));
}

static void unpack(const BYTE* image, Word* output)
{
    uint16_t cw, sw, tags;
    std::memcpy(&cw, image, 2);
    std::memcpy(&sw, image + 4, 2);
    std::memcpy(&tags, image + 8, 2);
    output[0] = Word(sw) | (Word(cw) << 16);
    output[1] = tags;
    std::memcpy(output + 2, image + 28, 80);
}

static bool value(Value function, BYTE* world, const Input& input, Output& output)
{
    if (input[23] > 255 || input[27] > 255 || input[31] > 1) return false;
    std::array<Word, 0x88 / 4> row;
    for (size_t i = 0; i < row.size(); ++i) row[i] = 0x613b54b7u ^ Word(i * 0x01010101u);
    row[0x5c / 4] = input[0]; row[0x60 / 4] = input[1]; row[0x68 / 4] = input[2];
    row[0x6c / 4] = input[3]; row[0x78 / 4] = input[4]; row[0x7c / 4] = input[5];
    row[0x80 / 4] = input[6]; row[0x84 / 4] = input[7];
    std::array<BYTE, 0x58> manager;
    manager.fill(0xa5);
    manager[0x3d] = static_cast<BYTE>(input[23]);
    manager[0x3e] = static_cast<BYTE>(input[27]);
    put(manager.data(), 0x44, input[24]); put(manager.data(), 0x4c, input[25]);
    put(manager.data(), 0x50, input[26]); put(manager.data(), 0x40, input[28]);
    put(manager.data(), 0x48, input[29]); put(manager.data(), 0x54, input[30]);
    auto expected_row = row;
    const auto expected_manager = manager;

    constexpr std::array<Word, 14> offsets{0x32a38, 0x79521c, 0x795220, 0x234ec, 0x234f0,
        0x3a740, 0x3a744, 0x3a748, 0x3a74c, 0x3a750, 0x3a754, 0x234f4, 0x234f8, 0x234d4};
    std::array<Word, offsets.size()> saved_globals;
    for (size_t i = 0; i < offsets.size(); ++i) {
        auto& cell = *reinterpret_cast<Word*>(world + offsets[i]);
        saved_globals[i] = cell;
        cell = input[9 + i];
    }
    // Include neighboring global words in the read-only checks.
    struct Region { Word offset, size; };
    constexpr std::array<Region, 4> regions{{{0x32a30, 0x10}, {0x795210, 0x20},
                                            {0x3a73c, 0x20}, {0x234c8, 0x38}}};
    std::array<std::array<BYTE, 0x38>, regions.size()> snapshots{};
    for (size_t i = 0; i < regions.size(); ++i)
        std::memcpy(snapshots[i].data(), world + regions[i].offset, regions[i].size);

    alignas(16) BYTE saved[512], state[108];
    __asm fxsave saved
    initialize(input[31], input[32]);
    function(row.data(), input[8], manager.data());
    __asm fnsave state
    __asm fxrstor saved
    output[0] = row[0x80 / 4];
    unpack(state, output.data() + 1);
    expected_row[0x80 / 4] = output[0];
    bool unchanged = row == expected_row && manager == expected_manager && (output[1] >> 16) == 0x007f;
    for (size_t i = 0; i < regions.size(); ++i)
        unchanged = std::memcmp(snapshots[i].data(), world + regions[i].offset, regions[i].size) == 0 && unchanged;
    for (size_t i = 0; i < offsets.size(); ++i)
        *reinterpret_cast<Word*>(world + offsets[i]) = saved_globals[i];
    return unchanged;
}

// The outer Control interface is copied into this fixture. The three wrappers
// forward to the original entries, preserving their x87 state and side effects.
constexpr size_t device_count = 6, event_count = 8, event_words = 7;
using PhaseInput = std::array<Word, 90>;
using PhaseOutput = std::array<Word, 118>;
using Phase = std::array<Word, 3>;
using Find = int (__stdcall*)(void*, Word, Word);
using Read = Word (__stdcall*)(void*, Word, Word, const Word**);
using Write = void (__stdcall*)(void*, Word, const Word*);

static Word get(const void* memory, size_t offset)
{
    Word word;
    std::memcpy(&word, static_cast<const BYTE*>(memory) + offset, sizeof(word));
    return word;
}

struct PhaseFixture {
    std::array<Word, 0x5c8 / 4> owner{};
    std::array<std::array<Word, 0x100 / 4>, device_count> devices{};
    std::array<Word, device_count> tags{}, slots{};
    std::array<const void*, 16> methods{};
    PhaseOutput* output{};
    Find find{};
    Read read{};
    Write write{};
    bool overflow{};

    void record(Word kind, Word first, Word second, Word result, const Word* phase)
    {
        auto& count = (*output)[61];
        if (count >= event_count) { overflow = true; return; }
        auto* event = output->data() + 62 + count++ * event_words;
        event[0] = kind; event[1] = first; event[2] = second; event[3] = result;
        if (phase) std::memcpy(event + 4, phase, 3 * sizeof(Word));
    }
};

static PhaseFixture* current_phase;

static int __stdcall phase_find(void* outer, Word start, Word tag)
{
    const int result = current_phase->find(outer, start, tag);
    current_phase->record(1, start, tag, static_cast<Word>(result), nullptr);
    return result;
}

static Word __stdcall phase_read(void* outer, Word row, Word selector, const Word** out)
{
    const auto result = current_phase->read(outer, row, selector, out);
    current_phase->record(2, row, selector, result, result ? *out : nullptr);
    return result;
}

static void __stdcall phase_write(void* outer, Word row, const Word* phase)
{
    current_phase->record(3, row, 0, 0, phase);
    current_phase->write(outer, row, phase);
}

static bool phase_dispatch(BYTE* control, BYTE* world, const PhaseInput& input, PhaseOutput& output)
{
    if (input[23] > 255 || input[27] > 255 || input[31] > 1 || input[39] > device_count ||
        (input[2] != 5 && input[2] != 6)) return false;
    PhaseFixture fixture;
    fixture.output = &output;
    const auto* native_methods = control + 0x3d1fc;
    fixture.find = reinterpret_cast<Find>(get(native_methods, 0x24));
    fixture.read = reinterpret_cast<Read>(get(native_methods, 0x0c));
    fixture.write = reinterpret_cast<Write>(get(native_methods, 0x38));
    if (reinterpret_cast<BYTE*>(fixture.find) != control + 0x2ea80 ||
        reinterpret_cast<BYTE*>(fixture.read) != control + 0x2e580 ||
        reinterpret_cast<BYTE*>(fixture.write) != control + 0x2eb70) return false;
    std::memcpy(fixture.methods.data(), native_methods, sizeof(fixture.methods));
    fixture.methods[0x24 / 4] = reinterpret_cast<const void*>(phase_find);
    fixture.methods[0x0c / 4] = reinterpret_cast<const void*>(phase_read);
    fixture.methods[0x38 / 4] = reinterpret_cast<const void*>(phase_write);
    fixture.owner[0x08 / 4] = reinterpret_cast<Word>(fixture.methods.data());
    fixture.owner[0x0c / 4] = reinterpret_cast<Word>(control + 0x3d1b4);
    fixture.owner[0x38 / 4] = reinterpret_cast<Word>(fixture.owner.data() + 3);
    fixture.owner[0x1ec / 4] = input[76];
    fixture.owner[0x5bc / 4] = reinterpret_cast<Word>(fixture.slots.data());
    fixture.owner[0x5c0 / 4] = input[39];
    for (size_t i = 0; i < device_count; ++i) {
        fixture.tags[i] = input[40 + i];
        auto& device = fixture.devices[i];
        fixture.slots[i] = reinterpret_cast<Word>(device.data());
        device[0x48 / 4] = reinterpret_cast<Word>(&fixture.tags[i]);
        device[0x2c / 4] = input[70 + i];
        device[0xec / 4] = input[77 + 2 * i];
        device[0xf0 / 4] = input[78 + 2 * i];
        const size_t at = fixture.tags[i] == 4 ? 0x94 / 4 : 0x9c / 4;
        for (size_t axis = 0; axis < 3; ++axis) device[at + axis] = input[52 + 3 * i + axis];
    }
    std::array<Word, 0x180 / 4> manager{};
    auto* manager_bytes = reinterpret_cast<BYTE*>(manager.data());
    manager[0x0c / 4] = reinterpret_cast<Word>(fixture.owner.data() + 2);
    manager[0x10 / 4] = reinterpret_cast<Word>(fixture.owner.data());
    manager_bytes[0x31] = static_cast<BYTE>(input[38] != 0);
    manager_bytes[0x32] = static_cast<BYTE>(input[37] != 0);
    for (size_t i = 0; i < device_count; ++i) manager_bytes[0x58 + 4 * i] = static_cast<BYTE>(input[46 + i] != 0);
    manager_bytes[0x3d] = static_cast<BYTE>(input[23]);
    manager_bytes[0x3e] = static_cast<BYTE>(input[27]);
    put(manager_bytes, 0x44, input[24]); put(manager_bytes, 0x4c, input[25]);
    put(manager_bytes, 0x50, input[26]); put(manager_bytes, 0x40, input[28]);
    put(manager_bytes, 0x48, input[29]); put(manager_bytes, 0x54, input[30]);
    std::array<Word, 0x88 / 4> row{};
    row[0] = input[33]; row[0x5c / 4] = input[0]; row[0x60 / 4] = input[1];
    row[0x64 / 4] = input[34]; row[0x68 / 4] = input[2]; row[0x6c / 4] = input[3];
    row[0x70 / 4] = input[35]; row[0x74 / 4] = input[36]; row[0x78 / 4] = input[4];
    row[0x7c / 4] = input[5]; row[0x80 / 4] = input[6]; row[0x84 / 4] = input[7];
    constexpr std::array<Word, 14> offsets{0x32a38, 0x79521c, 0x795220, 0x234ec, 0x234f0,
        0x3a740, 0x3a744, 0x3a748, 0x3a74c, 0x3a750, 0x3a754, 0x234f4, 0x234f8, 0x234d4};
    std::array<Word, offsets.size()> saved_globals;
    for (size_t i = 0; i < offsets.size(); ++i) {
        auto& cell = *reinterpret_cast<Word*>(world + offsets[i]);
        saved_globals[i] = cell; cell = input[9 + i];
    }
    auto& errno_cell = *reinterpret_cast<Word*>(control + 0x4957c);
    const Word saved_errno = errno_cell;
    errno_cell = input[89];
    alignas(16) BYTE saved[512], state[108];
    __asm fxsave saved
    initialize(input[31], input[32]);
    current_phase = &fixture;
    reinterpret_cast<Dispatch>(world + 0xfb40)(manager.data(), row.data());
    __asm fnsave state
    __asm fxrstor saved
    current_phase = nullptr;
    output[0] = row[0x80 / 4];
    unpack(state, output.data() + 1);
    for (size_t i = 0; i < device_count; ++i) {
        const auto& device = fixture.devices[i];
        const size_t at = fixture.tags[i] == 4 ? 0x94 / 4 : 0x9c / 4;
        for (size_t axis = 0; axis < 3; ++axis) output[23 + 3 * i + axis] = device[at + axis];
        output[41 + i] = device[0x2c / 4];
        output[47 + 2 * i] = device[0xec / 4]; output[48 + 2 * i] = device[0xf0 / 4];
    }
    output[59] = fixture.owner[0x1ec / 4]; output[60] = errno_cell;
    errno_cell = saved_errno;
    for (size_t i = 0; i < offsets.size(); ++i) *reinterpret_cast<Word*>(world + offsets[i]) = saved_globals[i];
    return !fixture.overflow && (output[1] >> 16) == 0x007f;
}

int wmain(int argc, wchar_t** argv)
{
    if (argc != 3 || (std::wcscmp(argv[1], L"value") != 0 && std::wcscmp(argv[1], L"phase") != 0) ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[2], GogCameraImage::control);
    if (!module) return 3;
    auto* world = reinterpret_cast<BYTE*>(GetModuleHandleW(L"World3D.dll"));
    if (!world) return 4;
    if (std::wcscmp(argv[1], L"phase") == 0) {
        PhaseInput input;
        for (;;) {
            const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
            if (!read && std::feof(stdin)) break;
            PhaseOutput output{};
            if (read != sizeof(input) || !phase_dispatch(reinterpret_cast<BYTE*>(module), world, input, output)) return 5;
            if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) return 6;
        }
        FreeLibrary(module);
        return std::fflush(stdout) == 0 ? 0 : 7;
    }
    const auto function = reinterpret_cast<Value>(world + 0x10a50);
    Input input;
    Output output;
    for (;;) {
        const size_t read = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(input) || !value(function, world, input, output)) return 5;
        if (std::fwrite(output.data(), 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 7;
}
