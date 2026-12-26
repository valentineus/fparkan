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
    Word mode, dt, mxcsr;
    Vec vector;
    Matrix current;
    Vec previous_velocity;
    uint16_t status, tags;
    Regs registers;
};

struct Response {
    Matrix current;
    Vec velocity;
    Word mxcsr;
    uint16_t control, status, tags, reserved;
    Regs registers;
};

static_assert(sizeof(Request) == 184);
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

static void __declspec(noinline) invoke(
    const BYTE* method, BYTE* state, const Vec* vector, Word dt,
    const BYTE* fp_in, BYTE* fp_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    auto* host_ptr = host;
    __asm {
        mov eax, host_ptr
        fxsave [eax]
        mov edx, fp_in
        frstor [edx]
        mov edx, mxcsr
        ldmxcsr [edx]

        push dt
        push vector
        mov ecx, state
        call method

        mov edx, fp_out
        fnsave [edx]
        mov edx, mxcsr
        stmxcsr [edx]
        mov eax, host_ptr
        fxrstor [eax]
    }
}

static bool run(const BYTE* image, const Request& in, Response& out) {
    if (in.mode > 1 || ((in.mxcsr & ~0x3f) != 0x1f80 && (in.mxcsr & ~0x3f) != 0x9f80))
        return false;
    alignas(16) std::array<BYTE, 0x310> owner;
    owner.fill(0xa5);
    put(owner.data(), 0x200, in.previous_velocity);
    put(owner.data(), 0x264, in.current);
    auto expected = owner;
    std::array<BYTE, 108> fp_in{}, fp_out{};
    put(fp_in.data(), 0, uint16_t{0x7f});
    put(fp_in.data(), 4, in.status);
    put(fp_in.data(), 8, in.tags);
    put(fp_in.data(), 28, in.registers);
    out.mxcsr = in.mxcsr;
    const auto* method = image + (in.mode == 0 ? 0x15920 : 0x15990);
    invoke(method, owner.data() + 0x1b4, &in.vector, in.dt, fp_in.data(), fp_out.data(), &out.mxcsr);
    out.current = get<Matrix>(owner.data(), 0x264);
    out.velocity = get<Vec>(owner.data(), 0x200);
    out.control = get<uint16_t>(fp_out.data(), 0);
    out.status = get<uint16_t>(fp_out.data(), 4);
    out.tags = get<uint16_t>(fp_out.data(), 8);
    out.registers = get<Regs>(fp_out.data(), 28);
    for (unsigned translation : {3, 7, 11}) {
        put(expected.data(), 0x264 + 4 * translation, out.current[translation]);
    }
    put(expected.data(), 0x200, out.velocity);
    const bool raw_velocity = in.mode != 0 || out.velocity == in.vector;
    return expected == owner && raw_velocity && out.mxcsr == in.mxcsr;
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
