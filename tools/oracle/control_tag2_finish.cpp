// Control.dll 0x29be0 with the original device resource getter.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Finish = void (__thiscall*)(void*, Word);
constexpr std::array<BYTE, 32> sha{
    0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
    0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e,
};

template<typename T> T read(const void* p, unsigned at) {
    T result;
    std::memcpy(&result, static_cast<const BYTE*>(p) + at, sizeof(result));
    return result;
}
template<typename T> void write(void* p, unsigned at, T value) {
    std::memcpy(static_cast<BYTE*>(p) + at, &value, sizeof(value));
}
struct Legacy {
    Word control, status, tags;
    std::array<Word, 4> pointers;
    std::array<std::array<BYTE, 10>, 8> st;
};
static_assert(sizeof(Legacy) == 108);

bool run(const std::array<Word, 29>& request, BYTE* image, std::array<BYTE, 92>& reply) {
    alignas(16) std::array<BYTE, 0x184> device;
    device.fill(0xa5);
    write(device.data(), 0, image + 0x3cbd8);
    write(device.data(), 0x11c, request[0]);
    write(device.data(), 0x0c, request[1]);
    write(device.data(), 0x14, request[2]);
    write(device.data(), 0x170, request[3]);
    write(device.data(), 0x17c, request[4]);
    write(device.data(), 0x78, request[5]);
    auto before = device;
    Legacy stack{};
    stack.control = 0x007f;
    stack.status = request[7] & 0xffff;
    stack.tags = request[8] & 0xffff;
    std::memcpy(stack.st.data(), request.data() + 9, 80);
    alignas(16) BYTE host[512]{};
    auto finish = reinterpret_cast<Finish>(image + 0x29be0);
    auto* state = &stack;
    auto* self = device.data();
    const Word now = request[6];
    __asm fxsave host
    __asm { mov eax, state }
    __asm { frstor [eax] }
    __asm { push now }
    __asm { mov ecx, self }
    __asm { call finish }
    __asm { mov eax, state }
    __asm { fnsave [eax] }
    __asm fxrstor host
    const auto indicator = read<Word>(device.data(), 0x17c);
    write(before.data(), 0x17c, indicator);
    if (device != before || (stack.control & 0xffff) != 0x007f) return false;
    write(reply.data(), 0, indicator);
    write(reply.data(), 4, stack.status & 0xffff);
    write(reply.data(), 8, stack.tags & 0xffff);
    std::memcpy(reply.data() + 12, stack.st.data(), 80);
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    if (read<Word>(image, 0x3cbd8 + 0x10) != reinterpret_cast<Word>(image + 0x21d00) ||
        read<Word>(image, 0x3cbd8 + 0x28) != reinterpret_cast<Word>(image + 0x29be0)) return 4;
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    std::array<Word, 29> request{};
    for (;;) {
        const auto n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(request)) return 5;
        std::array<BYTE, 92> reply{};
        if (!run(request, image, reply)) return 6;
        if (std::fwrite(reply.data(), 1, reply.size(), stdout) != reply.size()) return 7;
    }
    FreeLibrary(module);
    return 0;
}
