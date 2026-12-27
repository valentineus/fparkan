// Control.dll 0x20d90/0x20ea0. Binary x86 oracle for the secondary motion query.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Input {
    Word route, first, second;
    std::array<Word, 9> vectors;
    std::array<Word, 18> profile;
    Word status, tags;
    std::array<BYTE, 80> registers;
};
struct Result { Word status, tags; std::array<BYTE, 80> registers; };
struct FpuImage {
    Word control, status, tags, pointers[4];
    std::array<BYTE, 80> registers;
};
static_assert(sizeof(Input) == 208 && sizeof(Result) == 88 && sizeof(FpuImage) == 108);

template<class T> static void put(void* p, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(p) + offset, &value, sizeof(value));
}

static bool run(BYTE* dll, const Input& in, Result& out) {
    if (in.route > 1 || (!in.route && in.first <= 3 && in.second != 0xffffffff && in.second * 4 > 8))
        return false;
    alignas(16) std::array<BYTE, 0x48> device{};
    auto profile = in.profile;
    // The owner also contains the profile pointer at +0x46c.
    alignas(16) std::array<BYTE, 0x470> full_owner{};
    put(device.data(), 0x3c, full_owner.data());
    put(full_owner.data(), 0x46c, profile.data());
    constexpr unsigned bases[] = {0x1d4, 0x1c8, 0x254};
    for (unsigned i = 0; i < 3; ++i)
        std::memcpy(full_owner.data() + bases[i], in.vectors.data() + 3 * i, 12);
    const auto before_device = device;
    const auto before_owner = full_owner;
    const auto before_profile = profile;
    FpuImage before{0x007f, in.status, in.tags, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    void* receiver = device.data();
    void* entry = dll + (in.route ? 0x20d90 : 0x20ea0);
    const Word first = in.first, second = in.second;
    __asm {
        fxsave saved
        frstor before
        mov ecx, receiver
        push second
        push first
        call entry
        fnsave after
        fxrstor saved
    }
    out = {after.status & 0xffff, after.tags & 0xffff, after.registers};
    return device == before_device && full_owner == before_owner && profile == before_profile;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 1;
    auto module = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
    if (!module) return 2;
    for (;;) {
        Input input;
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes && std::feof(stdin)) break;
        Result result{};
        if (bytes != sizeof(input) || !run(reinterpret_cast<BYTE*>(module), input, result) ||
            std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 3;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 4;
}
