#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<BYTE, 80>;
struct Request {
    Word getter, offset;
    std::uint16_t status, tags;
    Registers registers;
};
struct Response {
    std::uint16_t control, status, tags, reserved;
    Registers registers;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 92 && sizeof(Response) == 88);

static bool run(const BYTE* getter, const Request& in, Response& out) {
    alignas(16) std::array<BYTE, 0xec> device;
    device.fill(0xa5);
    std::memcpy(device.data() + 0xe8, &in.offset, sizeof(in.offset));
    const auto expected_device = device;
    std::array<BYTE, 108> initial{}, result{};
    const std::uint16_t control = 0x007f;
    std::memcpy(initial.data(), &control, 2);
    std::memcpy(initial.data() + 4, &in.status, 2);
    std::memcpy(initial.data() + 8, &in.tags, 2);
    std::memcpy(initial.data() + 28, in.registers.data(), 80);
    alignas(16) BYTE host[512];
    auto* host_ptr = host;
    auto* device_ptr = device.data();
    auto* initial_ptr = initial.data();
    auto* result_ptr = result.data();
    Word eax_after, ecx_after, edx_after;
    __asm {
        mov eax, host_ptr
        fxsave [eax]
        mov eax, initial_ptr
        frstor [eax]
        mov eax, 0x11223344
        mov ecx, device_ptr
        mov edx, 0x55667788
        call getter
        mov eax_after, eax
        mov ecx_after, ecx
        mov edx_after, edx
        mov eax, result_ptr
        fnsave [eax]
        mov eax, host_ptr
        fxrstor [eax]
    }
    std::memcpy(&out.control, result.data(), 2);
    std::memcpy(&out.status, result.data() + 4, 2);
    std::memcpy(&out.tags, result.data() + 8, 2);
    std::memcpy(out.registers.data(), result.data() + 28, 80);
    return device == expected_device && eax_after == 0x11223344 &&
        ecx_after == reinterpret_cast<Word>(device_ptr) && edx_after == 0x55667788;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image || image[0x294b0] != 0xd9 || image[0x294b6] != 0xc3 ||
        image[0x21810] != 0xd9 || image[0x21816] != 0xc3) return 3;
    Word constant_address, constant;
    std::memcpy(&constant_address, image + 0x21812, 4);
    std::memcpy(&constant, image + 0x3b18c, 4);
    if (constant_address != reinterpret_cast<Word>(image + 0x3b18c) || constant != 0) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    Request request;
    for (;;) {
        const auto count = std::fread(&request, 1, sizeof(request), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(request)) return 5;
        Response response{};
        if (request.getter > 1) return 9;
        const auto getter = image + (request.getter == 0 ? 0x294b0 : 0x21810);
        if (!run(getter, request, response)) return 6;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 7;
    }
    return std::fflush(stdout) == 0 ? 0 : 8;
}
