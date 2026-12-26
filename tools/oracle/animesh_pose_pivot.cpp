#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Regs = std::array<BYTE, 80>;
using KeyRotation = std::array<int16_t, 4>;
static_assert(sizeof(void*) == 4);

struct Key {
    Vec position;
    Word frame;
    KeyRotation rotation;
};

struct Request {
    Word selector, alpha, weight, scale_enabled;
    std::array<Word, 4> endpoints;
    Vec scale;
    std::array<Key, 2> keys;
    Word cell, mxcsr;
    uint16_t status, tags;
    Regs registers;
};

struct Response {
    Vec pivot;
    Word cell, mxcsr, decode_scale;
    uint16_t control, status, tags, reserved;
    Regs registers;
};

static_assert(sizeof(Key) == 24);
static_assert(sizeof(Request) == 184);
static_assert(sizeof(Response) == 112);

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
    const BYTE* method, BYTE* mesh, Word selector, Word* pivot,
    const BYTE* x87_in, BYTE* x87_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    BYTE* host_memory = host;
    Word eax_result;
    __asm {
        mov edx, host_memory
        fxsave [edx]
        mov edx, x87_in
        frstor [edx]
        mov edx, mxcsr
        ldmxcsr [edx]
        push pivot
        push selector
        push mesh
        call method
        mov eax_result, eax
        mov edx, x87_out
        fnsave [edx]
        mov edx, mxcsr
        stmxcsr [edx]
        mov edx, host_memory
        fxrstor [edx]
    }
    return eax_result;
}

static bool run(const BYTE* image, BYTE* ngi, const Request& in, Response& out) {
    alignas(16) std::array<BYTE, 0x230> mesh{};
    alignas(16) std::array<BYTE, 0x130> node{};
    alignas(16) std::array<BYTE, 0xa0> model{};
    const std::array<uint16_t, 19> author{0, 0, 0, 1};
    const std::array<uint16_t, 8> frame_map{0, 0, 0, 0, 1, 1, 1, 1};
    std::array<Key, 2> keys = in.keys;
    const BYTE* vtable = image + 0x2057c;
    put(model.data(), 0, author.data());
    put(model.data(), 0x18, keys.data());
    put(model.data(), 0x1c, frame_map.data());
    put(model.data(), 0x9c, static_cast<Word>(frame_map.size()));
    put(node.data(), 0x12c, model.data());
    put(mesh.data(), 0, vtable);
    put(mesh.data(), 0x154, static_cast<BYTE>(in.scale_enabled));
    put(mesh.data(), 0x158, in.scale);
    put(mesh.data(), 0x1a8, node.data());
    put(mesh.data(), 0x1e4, in.endpoints);
    put(mesh.data(), 0x1f4, in.alpha);
    put(mesh.data(), 0x1f8, in.weight);
    const auto expected_mesh = mesh;
    const auto expected_node = node;
    const auto expected_model = model;

    std::array<BYTE, 108> x87_in{}, x87_out{};
    put(x87_in.data(), 0, uint16_t{0x007f});
    put(x87_in.data(), 4, in.status);
    put(x87_in.data(), 8, in.tags);
    put(x87_in.data(), 28, in.registers);
    if ((in.mxcsr & ~0x3f) != 0x1f80 && (in.mxcsr & ~0x3f) != 0x9f80) return false;
    // All keys and maps are fixture-owned. At least one phase is selected.
    // Requests with invalid times/weights are excluded by the Rust generator.
    put(ngi, 0x3722c, in.cell);
    out.mxcsr = in.mxcsr;
    out.pivot.fill(0x7fc0def1);
    const Word eax = invoke(image + 0x5df0, mesh.data(), in.selector, out.pivot.data(),
                            x87_in.data(), x87_out.data(), &out.mxcsr);
    out.cell = get<Word>(ngi, 0x3722c);
    out.decode_scale = get<Word>(image, 0x26c60);
    out.control = get<uint16_t>(x87_out.data(), 0);
    out.status = get<uint16_t>(x87_out.data(), 4);
    out.tags = get<uint16_t>(x87_out.data(), 8);
    out.registers = get<Regs>(x87_out.data(), 28);
    return eax == reinterpret_cast<Word>(out.pivot.data())
        && mesh == expected_mesh && node == expected_node && model == expected_model
        && std::memcmp(keys.data(), in.keys.data(), sizeof(keys)) == 0;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    const auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 3;
    if (get<const BYTE*>(image + 0x2057c, 0x80) != image + 0x5df0) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 5;
    Request input;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) break;
        if (bytes != sizeof(input)) return 6;
        Response response{};
        if (!run(image, ngi, input, response)) return 7;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
