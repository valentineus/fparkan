#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Matrix = std::array<Word, 16>;
using Regs = std::array<BYTE, 80>;
static_assert(sizeof(void*) == 4);

struct Request {
    Word flags, denominator, old_rate, selector;
    Vec vector;
    Matrix current, previous;
    Vec cached_delta;
    uint16_t status, tags;
    Regs registers;
};

struct Response {
    Matrix previous;
    Vec cached_delta;
    Word rate;
    uint16_t control, status, tags, reserved;
    Regs registers;
};

static_assert(sizeof(Request) == 252);
static_assert(sizeof(Response) == 168);

template<class T>
static void put(BYTE* base, unsigned offset, const T& value) {
    std::memcpy(base + offset, &value, sizeof(value));
}

template<class T>
static T get(const BYTE* base, unsigned offset) {
    T value;
    std::memcpy(&value, base + offset, sizeof(value));
    return value;
}

static Word __declspec(noinline) invoke(
    const BYTE* copy, const BYTE* rate, BYTE* pose, BYTE* device, const Vec* vector,
    const BYTE* initial_fp, BYTE* after_copy, BYTE* result_fp
) {
    alignas(16) BYTE host[512];
    auto* host_ptr = host;
    Word copied;
    __asm {
        mov eax, host_ptr
        fxsave [eax]
        mov edx, initial_fp
        frstor [edx]

        mov ecx, pose
        call copy
        mov copied, eax
        mov edx, after_copy
        fnsave [edx]
        frstor [edx]

        push vector
        mov ecx, device
        call rate
        mov edx, result_fp
        fnsave [edx]

        mov eax, host_ptr
        fxrstor [eax]
    }
    return copied;
}

static bool run(const BYTE* image, const Request& in, Response& out) {
    if (in.selector >= 4) return false;
    alignas(16) std::array<BYTE, 0x360> owner;
    alignas(16) std::array<BYTE, 0x110> device;
    owner.fill(0xa5);
    device.fill(0x5a);
    put(owner.data(), 0x264, in.current);
    put(owner.data(), 0x2a4, in.previous);
    put(owner.data(), 0x33c, in.cached_delta);
    auto expected_owner = owner;
    put(expected_owner.data(), 0x2a4, in.current);
    put(expected_owner.data(), 0x33c, Vec{});

    std::array<Word, 3> mode{0, 0, in.flags};
    std::array<std::array<Word, 8>, 4> descriptors{};
    std::array<std::array<Word, 5>, 4> rows{};
    for (Word i = 0; i != rows.size(); ++i) {
        descriptors[i][7] = 0x3f800000 + i;
        rows[i][0] = reinterpret_cast<Word>(descriptors[i].data());
    }
    descriptors[in.selector][7] = in.denominator;
    const std::array<Word, 2> row_table{0, reinterpret_cast<Word>(rows.data())};
    const Word active = in.selector;
    put(device.data(), 0x1c, &active);
    put(device.data(), 0x28, row_table.data());
    put(device.data(), 0x48, mode.data());
    put(device.data(), 0xe8, in.old_rate);
    auto expected_device = device;
    const auto expected_descriptors = descriptors;

    std::array<BYTE, 108> initial_fp{}, after_copy{}, result_fp{};
    put(initial_fp.data(), 0, uint16_t{0x007f});
    put(initial_fp.data(), 4, in.status);
    put(initial_fp.data(), 8, in.tags);
    put(initial_fp.data(), 28, in.registers);
    const Word eax = invoke(image + 0x145b0, image + 0x28990,
                            owner.data() + 0x1b4, device.data(), &in.vector,
                            initial_fp.data(), after_copy.data(), result_fp.data());
    const bool fpu_unchanged = get<uint16_t>(after_copy.data(), 0) == 0x007f &&
        get<uint16_t>(after_copy.data(), 4) == in.status &&
        get<uint16_t>(after_copy.data(), 8) == in.tags &&
        get<Regs>(after_copy.data(), 28) == in.registers;
    out.previous = get<Matrix>(owner.data(), 0x2a4);
    out.cached_delta = get<Vec>(owner.data(), 0x33c);
    out.rate = get<Word>(device.data(), 0xe8);
    out.control = get<uint16_t>(result_fp.data(), 0);
    out.status = get<uint16_t>(result_fp.data(), 4);
    out.tags = get<uint16_t>(result_fp.data(), 8);
    out.registers = get<Regs>(result_fp.data(), 28);
    put(expected_device.data(), 0xe8, out.rate);
    return eax == reinterpret_cast<Word>(owner.data() + 0x33c)
        && fpu_unchanged && owner == expected_owner && device == expected_device
        && descriptors == expected_descriptors;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image || get<Word>(image, 0x3bb48) != 0xbf800000) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    Request input;
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(input)) return 5;
        Response response{};
        if (!run(image, input, response)) return 6;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 7;
    }
    return std::fflush(stdout) == 0 ? 0 : 8;
}
