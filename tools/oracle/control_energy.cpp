// From an x86 Native Tools command prompt at the repository root:
// if not exist target\oracle mkdir target\oracle
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/control_energy.obj tools/oracle/control_energy.cpp /link /OUT:target/oracle/control_energy.exe
// PowerShell:
// .\target\oracle\control_energy.exe 'C:\GOG Games\Parkan - Iron Strategy\Control.dll'
// The probe verifies the GOG DLL SHA-256 before mapping it. It calls the native
// property and checks the subsequent percentage arithmetic on the hardware x87.

#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <initializer_list>

template<typename T> T read(const void* object, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(object) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* object, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(object) + offset, &value, sizeof(T));
}

float as_float(uint32_t bits) {
    return read<float>(&bits, 0);
}

struct DeviceInput {
    float coefficient;
    float multiplier;
    uint32_t descriptor_tag = 19;
};

using Query = uint32_t (__stdcall*)(void*, uint32_t, const float**);
using ConstructDevice = void* (__thiscall*)(void*);

int32_t round_percentage(float ratio) {
    const float hundred = 100.0f;
    int64_t rounded;
    __asm {
        fld dword ptr [ratio]
        fmul dword ptr [hundred]
        fistp qword ptr [rounded]
    }
    return static_cast<int32_t>(rounded);
}

bool test(BYTE* dll, const char* name, std::initializer_list<DeviceInput> input,
          bool expected_ok, uint32_t expected_bits, int expected_percent, int expected_cut) {
    alignas(4) std::array<BYTE, 0x670> owner{};
    alignas(4) std::array<std::array<BYTE, 0x94>, 4> device{};
    alignas(4) std::array<std::array<uint32_t, 44>, 4> descriptor{};
    std::array<void*, 4> pointers{};
    if (input.size() > pointers.size()) return false;

    auto construct = reinterpret_cast<ConstructDevice>(dll + 0x22980);
    unsigned index = 0;
    for (const auto& entry : input) {
        auto* current = device[index].data();
        if (construct(current) != current || read<BYTE*>(current, 0) != dll + 0x3c608) {
            return false;
        }
        descriptor[index][0] = entry.descriptor_tag;
        write(current, 0x48, descriptor[index].data());
        write(current, 0x54, entry.coefficient);
        write(current, 0x4c, entry.multiplier);
        pointers[index++] = current;
    }

    write(owner.data(), 4, dll + 0x3d254);
    write(owner.data(), 0x0c, dll + 0x3d1b4);
    write(owner.data(), 0x38, owner.data() + 0x0c);
    write(owner.data(), 0x5bc, pointers.data());
    write(owner.data(), 0x5c0, index);
    const auto owner_before = owner;
    const auto device_before = device;
    const auto descriptor_before = descriptor;
    const auto pointers_before = pointers;

    const auto query = read<Query>(dll + 0x3d254, 0x14);
    if (reinterpret_cast<BYTE*>(query) != dll + 0x31af0 ||
        read<BYTE*>(dll + 0x3d1b4, 0x10) != dll + 0x2b410) return false;
    const float* output = nullptr;
    const auto status = query(owner.data() + 4, 0x73, &output);
    if (output != reinterpret_cast<const float*>(dll + 0x434b4) || owner != owner_before ||
        device != device_before || descriptor != descriptor_before || pointers != pointers_before) return false;

    // This is the cockpit arithmetic in isolation, with the DLL value as input.
    const auto percent = round_percentage(*output);
    const int clamped = percent < 0 ? 0 : (percent > 100 ? 100 : percent);
    const int cut = (100 - clamped) * 94 / 100;
    const auto bits = read<uint32_t>(output, 0);
    std::printf("%s\t%u\t%08x\t%d\t%d\n", name, status, bits, percent, cut);
    return status == unsigned(expected_ok) && bits == expected_bits && percent == expected_percent && cut == expected_cut;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) {
        std::fputs("Usage: control_energy.exe <GOG Control.dll>\n", stderr);
        return 1;
    }
    auto* dll = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    }));
    if (!dll) {
        std::fputs("Cannot map Control.dll with known GOG SHA-256\n", stderr);
        return 3;
    }
    // The property uses two zero-initialized scratch values. Model the
    // post-initialization state in this private mapping before the query.
    dll[0x434a0] |= 3;
    const unsigned short control = 0x007f;
    unsigned short previous;
    __asm fnstcw previous
    __asm fldcw control

    const float threshold = as_float(0x3e47ae14);
    const float below = as_float(0x3e47ae13);
    const float green = as_float(0x3f4b851f);
    bool ok = true;
    std::puts("case\tproperty_ok\tproperty_bits\tx87_percent\tcut");
    ok &= test(dll, "empty", {}, false, 0, 0, 94);
    ok &= test(dll, "zero_capacity", {{0.0f, 0.8f}}, false, 0, 0, 94);
    ok &= test(dll, "exact_half_even", {{8.0f, 0.125f}}, true, 0x3e000000, 12, 82);
    ok &= test(dll, "below_20", {{1.0f, below}}, true, 0x3e47ae13, 19, 76);
    ok &= test(dll, "one_39_of_200", {{200.0f, threshold}}, true, 0x3e47ae14, 20, 75);
    ok &= test(dll, "multiple_39_of_200", {{40.0f, 0.375f}, {160.0f, 0.15f}}, true, 0x3e47ae14, 20, 75);
    ok &= test(dll, "below_80", {{1.0f, as_float(0x3f4b851e)}}, true, 0x3f4b851e, 79, 19);
    ok &= test(dll, "one_159_of_200", {{200.0f, green}}, true, 0x3f4b851f, 80, 18);
    ok &= test(dll, "negative_base", {{200.0f, threshold}, {-1.0f, 7.0f}}, true, 0x3f800000, 100, 0);
    ok &= test(dll, "negative_ratio", {{200.0f, -threshold}}, true, 0xbe47ae14, -20, 94);
    ok &= test(dll, "minus_one_ratio", {{1.0f, -1.0f}}, true, 0xbf800000, -100, 94);
    ok &= test(dll, "non_energy_descriptor", {{100.0f, 0.5f, 9}}, false, 0, 0, 94);
    ok &= test(dll, "above_full", {{200.0f, 1.25f}}, true, 0x3fa00000, 125, 0);
    ok &= test(dll, "per_row_rounding", {{1.0f, 16777216.0f}, {1.0f, 1.0f}, {1.0f, -16777216.0f}}, true, 0, 0, 94);

    __asm fldcw previous
    FreeLibrary(reinterpret_cast<HMODULE>(dll));
    return ok ? 0 : 5;
}
