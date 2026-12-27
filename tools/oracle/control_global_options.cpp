// Standalone x86 oracle for Control.dll +0x12680 and +0x126f0.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

static void invoke(const BYTE* function) {
    __asm {
        call function
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    auto image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    BYTE* memory = image + 0x435e0;
    std::array<BYTE, 0x120> startup{};
    std::memcpy(startup.data(), memory, startup.size());
    for (;;) {
        std::array<BYTE, 0x124> input{};
        auto size = std::fread(input.data(), 1, input.size(), stdin);
        if (!size && std::feof(stdin)) return 0;
        if (size != input.size()) return 4;
        std::uint32_t mode = 0;
        std::memcpy(&mode, input.data(), sizeof(mode));
        if (mode > 2) return 4;
        if (mode != 2) {
            std::memcpy(memory, input.data() + 4, startup.size());
            if (mode == 1) invoke(image + 0x12680);
            invoke(image + 0x126f0);
        }
        std::array<BYTE, 0x120> output{};
        std::memcpy(output.data(), memory, output.size());
        std::memcpy(memory, startup.data(), startup.size());
        if (std::fwrite(output.data(), 1, output.size(), stdout) != output.size()) return 4;
    }
}
