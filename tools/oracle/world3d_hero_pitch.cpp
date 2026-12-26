#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

// From an x86 Native Tools Command Prompt at the repository root:
// mkdir target\oracle\world3d-hero-pitch
// cl /nologo /std:c++20 /EHsc /W4 /O2 /MT /Fotarget\oracle\world3d-hero-pitch\ /Fetarget\oracle\world3d-hero-pitch\world3d_hero_pitch.exe tools\oracle\world3d_hero_pitch.cpp
// target\oracle\world3d-hero-pitch\world3d_hero_pitch.exe "%WORLD3D_DLL%"

struct Control {
    uintptr_t* methods;
    float angles[3];
    unsigned writes;
    bool free_look;
};

static uint32_t Bits(float value) {
    uint32_t bits;
    std::memcpy(&bits, &value, sizeof(bits));
    return bits;
}

static float Float(uint32_t bits) {
    float value;
    std::memcpy(&value, &bits, sizeof(value));
    return value;
}

static int __stdcall Find(Control* self, unsigned index, unsigned type) {
    return index == 0 && (self->free_look ? type == 4 : type != 0) ? 0 : -1;
}

static int __stdcall Read(Control* self, unsigned index, unsigned selector, float** out) {
    if (index != 0 || selector != 1) return 0;
    *out = self->angles;
    return 1;
}

static int __stdcall Write(Control* self, unsigned index, const float* angles) {
    if (index != 0) return 0;
    if (self->free_look) {
        for (unsigned i = 0; i < 3; ++i) self->angles[i] = angles[i];
    } else {
        self->angles[1] = angles[1];
    }
    ++self->writes;
    return 1;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || sizeof(void*) != 4) return 1;
    const HMODULE module = map_gog_image(argv[1], 208896, {
        0x17, 0xe4, 0xa3, 0x08, 0x9b, 0x25, 0x83, 0xa8,
        0xcf, 0x23, 0x56, 0xc9, 0xdb, 0x03, 0x90, 0xb1,
        0xab, 0xa1, 0x38, 0x35, 0x6a, 0x09, 0x13, 0x0d,
        0x79, 0xb4, 0xe7, 0xe4, 0x79, 0x1d, 0xa6, 0x1e,
    });
    if (!module) return 2;
    auto* lib = reinterpret_cast<BYTE*>(module);
    using Dispatch = void(__stdcall*)(void*, void*);
    using MouseDirection = void(__stdcall*)(int, int, int, int);
    auto dispatch = reinterpret_cast<Dispatch>(lib + 0xfb40);
    auto inverse = reinterpret_cast<MouseDirection>(lib + 0x10e10);
    auto* filtered = reinterpret_cast<float*>(lib + 0x795220);
    MEMORY_BASIC_INFORMATION region = {};
    if (!VirtualQuery(filtered, &region, sizeof(region)) || region.State != MEM_COMMIT ||
        !(region.Protect & (PAGE_READWRITE | PAGE_WRITECOPY)) || (region.Protect & PAGE_GUARD)) {
        FreeLibrary(module);
        return 3;
    }

    uint32_t manager[0x180 / 4] = {};
    uint32_t command[0x84 / 4] = {};
    uintptr_t methods[15] = {};
    Control turret = {methods, {0.5f, Float(0x3e8ba2e9), 0.5f}, 0, false};
    methods[0x0c / 4] = reinterpret_cast<uintptr_t>(&Read);
    methods[0x24 / 4] = reinterpret_cast<uintptr_t>(&Find);
    methods[0x38 / 4] = reinterpret_cast<uintptr_t>(&Write);
    manager[0xc / 4] = reinterpret_cast<uintptr_t>(&turret);
    reinterpret_cast<BYTE*>(manager)[0x31] = 1;
    reinterpret_cast<BYTE*>(manager)[0x32] = 1;
    reinterpret_cast<BYTE*>(manager)[0x58] = 1;
    command[0] = 1;
    command[0x5c / 4] = 0x1ff;
    command[0x64 / 4] = 0x100;
    command[0x68 / 4] = 6;
    command[0x70 / 4] = 1;
    command[0x74 / 4] = 1;
    command[0x80 / 4] = 2;
    const float scalar = 0.25f;
    std::memcpy(&command[0x6c / 4], &scalar, sizeof(scalar));

    unsigned short saved, env = 0x007f;
    __asm fnstcw saved
    __asm fldcw env
    inverse(0, 1, 0, 0);
    bool ok = true;
    const auto step = [&](const char* label, uint32_t input) {
        *filtered = Float(input);
        const uint32_t before = Bits(turret.angles[1]);
        turret.writes = 0;
        dispatch(manager, command);
        std::printf("pitch\tcase=%s\tfiltered=%08x\tphase_before=%08x\tphase_after=%08x\twrites=%u\n",
            label, Bits(*filtered), before, Bits(turret.angles[1]), turret.writes);
        ok &= turret.writes == 1;
    };
    step("positive", 0x42d40a3e);
    *filtered = 0.0f;
    std::printf("pitch\tcase=zero_filter_frame\tfiltered=%08x\tphase=%08x\tdispatch=none\n",
        Bits(*filtered), Bits(turret.angles[1]));
    step("negative", 0xc2d40a3e);
    turret.angles[1] = 0.0f;
    step("phase_zero", 0x42d40a3e);
    turret.angles[1] = 1.0f;
    step("phase_one", 0xc2d40a3e);
    turret.angles[1] = 0.99f;
    step("upper_clamp", Bits(-300.0f));
    turret.angles[1] = 0.01f;
    step("lower_clamp", Bits(300.0f));
    command[0] = 0;
    command[0x5c / 4] = 0x2a;
    const float center = 0.5f;
    std::memcpy(&command[0x6c / 4], &center, sizeof(center));
    step("center", 0);

    turret = {methods, {0.5f, 0.5f, 0.5f}, 0, true};
    command[0x64 / 4] = 4;
    auto* filtered_xy = reinterpret_cast<float*>(lib + 0x79521c);
    for (unsigned index = 0; index < 4; ++index) {
        const unsigned axis = index % 2;
        const bool free_center = index >= 2;
        command[0] = free_center ? 0 : 1;
        command[0x5c / 4] = free_center ? 0x2a : 0x1fe + axis;
        command[0x68 / 4] = 5 + axis;
        command[0x74 / 4] = free_center || axis == 1;
        const float free_scalar = free_center ? 0.5f : (axis == 0 ? 0.1f : 0.15f);
        std::memcpy(&command[0x6c / 4], &free_scalar, sizeof(free_scalar));
        filtered_xy[0] = Float(free_center ? 0 : 0x42be0000);
        filtered_xy[1] = Float(free_center ? 0 : 0xc2e40001);
        const uint32_t x = Bits(turret.angles[0]), y = Bits(turret.angles[1]);
        turret.writes = 0;
        dispatch(manager, command);
        std::printf("free\tstep=%u\taxis=%u\tcenter=%u\tfiltered=%08x,%08x"
            "\tphase=%08x,%08x->%08x,%08x\twrites=%u\n", index, axis, free_center ? 1 : 0,
            Bits(filtered_xy[0]), Bits(filtered_xy[1]), x, y, Bits(turret.angles[0]),
            Bits(turret.angles[1]), turret.writes);
        ok &= turret.writes == 1;
    }
    __asm fldcw saved
    FreeLibrary(module);
    return ok ? 0 : 4;
}
