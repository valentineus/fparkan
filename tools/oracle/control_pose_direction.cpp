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

struct Request {
    Word leaf, bypass, owner_mode, scene_enabled;
    Vec velocity, caps, lower, upper;
    Matrix matrix;
    Word mxcsr;
    uint16_t status, tags;
    Regs registers;
};

struct Response {
    Vec direction, velocity;
    Word mxcsr;
    uint16_t control, status, tags, reserved;
    Regs registers;
};

static_assert(sizeof(Request) == 216);
static_assert(sizeof(Response) == 116);

static Word __declspec(noinline) invoke(
    const BYTE* image, const Request& input, BYTE* owner, BYTE* phase,
    Vec* direction, const BYTE* fp_in, BYTE* fp_out, Word* csr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word result;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, csr
        ldmxcsr [eax]

        mov ecx, input
        cmp dword ptr [ecx], 0
        jne prepare_body
        add ecx, 10h
        push ecx
        push direction
        mov ecx, phase
        mov eax, image
        add eax, 1160h
        call eax
        jmp prepare_finish
    prepare_body:
        push dword ptr [ecx + 4]
        push phase
        push direction
        mov ecx, owner
        add ecx, 1b4h
        mov eax, image
        add eax, 14610h
        call eax
    prepare_finish:
        mov result, eax
        mov edx, fp_out
        fnsave [edx]
        mov edx, csr
        stmxcsr [edx]
        mov edx, context
        fxrstor [edx]
    }
    return result;
}

static bool run(const BYTE* image, const Request& input, Response& out) {
    const Word control = input.mxcsr & ~0x3fu;
    if (input.leaf > 1 || (control != 0x1f80 && control != 0x9f80)) return false;
    std::array<BYTE, 0x650> owner;
    owner.fill(0xa5);
    auto* phase = owner.data() + 0x100;
    std::array<BYTE, 0x30> caps{};
    put(caps.data(), 0x18, input.caps);
    put(phase, 0x24, input.lower);
    put(phase, 0x30, input.upper);
    put(owner.data(), 0x1b8, owner.data());
    put(owner.data(), 0x1c8, input.velocity);
    put(owner.data(), 0x2a4, input.matrix);
    put(owner.data(), 0x35c, static_cast<BYTE>(input.owner_mode));
    put(owner.data(), 0x364, caps.data());
    put(owner.data(), 0x618, static_cast<BYTE>(input.scene_enabled));
    auto expected = owner;
    std::array<BYTE, 108> fp_in{}, fp_out{};
    put(fp_in.data(), 0, uint16_t{0x007f});
    put(fp_in.data(), 4, input.status);
    put(fp_in.data(), 8, input.tags);
    put(fp_in.data(), 28, input.registers);
    out.mxcsr = input.mxcsr;
    const Word result = invoke(image, input, owner.data(), phase, &out.direction,
                               fp_in.data(), fp_out.data(), &out.mxcsr);
    out.velocity = get<Vec>(owner.data(), 0x1c8);
    out.control = get<uint16_t>(fp_out.data(), 0);
    out.status = get<uint16_t>(fp_out.data(), 4);
    out.tags = get<uint16_t>(fp_out.data(), 8);
    out.registers = get<Regs>(fp_out.data(), 28);
    if (input.leaf == 1) put(expected.data(), 0x1c8, out.velocity);
    return result == reinterpret_cast<Word>(&out.direction) && owner == expected
        && out.mxcsr == input.mxcsr;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 3;
    const auto table = get<const BYTE*>(image, 0x3b0a8);
    if (!table || get<const BYTE*>(table, 0x1c) != ngi + 0x240a0) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 5;
    Request request;
    for (;;) {
        const auto count = std::fread(&request, 1, sizeof(request), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(request)) return 6;
        Response response{};
        if (!run(image, request, response)) return 7;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
