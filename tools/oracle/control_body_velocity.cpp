#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Matrix = std::array<Word, 16>;
using Profile = std::array<Word, 27>;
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
    Vec requested, velocity, previous;
    Matrix current, prior;
    Vec slope;
    Profile profile;
    Word dt, scalar, mxcsr;
    BYTE disabled, slope_enabled, link_enabled, bypass;
    uint16_t status, tags;
    Regs registers;
};

struct Fp {
    uint16_t control, status, tags, reserved;
    Regs registers;
};

struct Response {
    Vec velocity, delta;
    Word mxcsr;
    Fp fp;
    Word calls, callback_mxcsr;
    Fp callback_fp;
    Vec callback_velocity, callback_previous;
};

static_assert(sizeof(Request) == 384);
static_assert(sizeof(Fp) == 88);
static_assert(sizeof(Response) == 236);

// The direction mode constructs a native receiver in guarded storage, then
// calls 0x16020 with distinct source and destination vectors.
using Fpu = std::array<BYTE, 108>;
using Receiver = std::array<BYTE, 80>;
struct DirectionRequest {
    Matrix matrix;
    Vec vector;
    Word mxcsr;
    uint16_t status, tags;
    Regs registers;
    Word receiver_offset;
};
struct DirectionFirst {
    Receiver receiver;
    Word eax_is_receiver, mxcsr;
    Fp fp;
};
struct DirectionSecond {
    Receiver receiver;
    Vec vector;
    Word eax_is_table, mxcsr;
    Fp fp;
};
struct DirectionResponse { DirectionFirst first; DirectionSecond second; };
static_assert(sizeof(DirectionRequest) == 168);
static_assert(sizeof(DirectionFirst) == 176);
static_assert(sizeof(DirectionSecond) == 188);
static_assert(sizeof(DirectionResponse) == 364);

struct Provider {
    const Word* table;
    BYTE* state;
    Word scalar, calls, mxcsr;
    Fp fp;
    Vec velocity, previous;
};

static Fp decode_fp(const BYTE* image) {
    Fp fp{};
    fp.control = get<uint16_t>(image, 0);
    fp.status = get<uint16_t>(image, 4);
    fp.tags = get<uint16_t>(image, 8);
    fp.registers = get<Regs>(image, 28);
    return fp;
}

// Run each call with the supplied x87 image and return its exact FNSAVE
// image. FXSAVE/FXRSTOR keep the fixture's own floating-point state intact.
static void __declspec(noinline) direction_copy(
    const BYTE* method, BYTE* receiver, const BYTE* source, Word* eax_result,
    const BYTE* fp_in, BYTE* fp_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
        push source
        mov ecx, receiver
        call method
        mov edx, eax
        mov eax, eax_result
        mov [eax], edx
        mov eax, fp_out
        fnsave [eax]
        mov eax, mxcsr
        stmxcsr [eax]
        mov eax, context
        fxrstor [eax]
    }
}

static void __declspec(noinline) direction_transform(
    const BYTE* method, BYTE* destination, const BYTE* receiver, const BYTE* source,
    Word* eax_result, const BYTE* fp_in, BYTE* fp_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
        push source
        mov ecx, destination
        mov edx, receiver
        call method
        mov edx, eax
        mov eax, eax_result
        mov [eax], edx
        mov eax, fp_out
        fnsave [eax]
        mov eax, mxcsr
        stmxcsr [eax]
        mov eax, context
        fxrstor [eax]
    }
}

static bool run_direction(const BYTE* image, const BYTE* table, const DirectionRequest& input,
                          DirectionResponse& out) {
    if ((input.receiver_offset & ~0x0cu) || (input.mxcsr & ~0x3fu) != 0x1f80u) return false;
    alignas(16) std::array<BYTE, 112> storage;
    alignas(16) std::array<BYTE, 96> source;
    std::array<BYTE, 28> vector_in, vector_out;
    storage.fill(0xa5);
    source.fill(0x5a);
    vector_in.fill(0x69);
    vector_out.fill(0x96);
    auto* receiver = storage.data() + 16 + input.receiver_offset;
    auto* matrix = source.data() + 16;
    auto* from = vector_in.data() + 8;
    auto* to = vector_out.data() + 8;
    put(matrix, 0, input.matrix);
    put(from, 0, input.vector);
    auto expected_source = source;
    auto expected_vector_in = vector_in;
    auto expected_vector_out = vector_out;
    auto expected_storage = storage;
    const auto offset = 16u - input.receiver_offset;
    const auto aligned = reinterpret_cast<Word>(receiver + offset);
    put(expected_storage.data() + 16 + input.receiver_offset, 0, aligned);
    put(expected_storage.data() + 16 + input.receiver_offset, offset, input.matrix);
    Fpu fp_in{}, fp_first{}, fp_second{};
    put(fp_in.data(), 0, uint16_t{0x007f});
    put(fp_in.data(), 4, input.status);
    put(fp_in.data(), 8, input.tags);
    put(fp_in.data(), 28, input.registers);
    Word first_eax = 0, second_eax = 0, csr = input.mxcsr;
    direction_copy(image + 0x16000, receiver, matrix, &first_eax, fp_in.data(), fp_first.data(), &csr);
    if (first_eax != reinterpret_cast<Word>(receiver) || storage != expected_storage ||
        source != expected_source || vector_in != expected_vector_in || csr != input.mxcsr) return false;
    out.first.receiver = get<Receiver>(receiver, 0);
    put(out.first.receiver.data(), 0, offset);
    out.first.eax_is_receiver = 1;
    out.first.mxcsr = csr;
    out.first.fp = decode_fp(fp_first.data());

    direction_transform(image + 0x16020, to, receiver, from, &second_eax,
                        fp_first.data(), fp_second.data(), &csr);
    if (second_eax != reinterpret_cast<Word>(table) || storage != expected_storage ||
        source != expected_source || vector_in != expected_vector_in) return false;
    out.second.receiver = get<Receiver>(receiver, 0);
    put(out.second.receiver.data(), 0, offset);
    out.second.vector = get<Vec>(to, 0);
    put(expected_vector_out.data(), 8, out.second.vector);
    if (vector_out != expected_vector_out) return false;
    out.second.eax_is_table = 1;
    out.second.mxcsr = csr;
    out.second.fp = decode_fp(fp_second.data());
    return true;
}

static void __declspec(noinline) __stdcall scalar_provider(Provider* self, const Word** output) {
    alignas(16) BYTE image[108]{};
    auto* image_ptr = image;
    auto* csr = &self->mxcsr;
    __asm {
        mov eax, image_ptr
        fnsave [eax]
        frstor [eax]
        mov eax, csr
        stmxcsr [eax]
    }
    self->fp = decode_fp(image);
    self->velocity = get<Vec>(self->state, 0x14);
    self->previous = get<Vec>(self->state, 0x170);
    ++self->calls;
    *output = &self->scalar;
}

static void __declspec(noinline) invoke(
    const BYTE* method, BYTE* state, void* unused, Word dt, Word bypass,
    const BYTE* fp_in, BYTE* fp_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
        push bypass
        push dt
        push unused
        mov ecx, state
        call method
        mov edx, fp_out
        fnsave [edx]
        mov edx, mxcsr
        stmxcsr [edx]
        mov eax, context
        fxrstor [eax]
    }
}

static bool run(const BYTE* image, const Request& input, Response& out) {
    if ((input.mxcsr & ~0xe03fu) != 0x1f80u) return false;
    alignas(16) std::array<BYTE, 0x800> owner;
    owner.fill(0xa5);
    auto* state = owner.data() + 0x1b4;
    std::array<Word, 5> table{};
    table[4] = reinterpret_cast<Word>(&scalar_provider);
    Provider provider{table.data(), state, input.scalar, 0, 0, {}, {}, {}};
    Profile profile = input.profile;
    put(owner.data(), 0x44, &provider);
    put(owner.data(), 0x618, input.link_enabled);
    put(state, 0x04, owner.data());
    put(state, 0x08, input.requested);
    put(state, 0x14, input.velocity);
    put(state, 0x170, input.previous);
    put(state, 0xb0, input.current);
    put(state, 0xf0, input.prior);
    put(state, 0x194, input.slope);
    put(state, 0x1a8, input.disabled);
    put(state, 0x1aa, input.slope_enabled);
    put(state, 0x1b0, profile.data());
    const auto expected_profile = profile;
    auto expected = owner;
    std::array<BYTE, 108> fp_in{}, fp_out{};
    put(fp_in.data(), 0, uint16_t{0x007f});
    put(fp_in.data(), 4, input.status);
    put(fp_in.data(), 8, input.tags);
    put(fp_in.data(), 28, input.registers);
    out.mxcsr = input.mxcsr;
    invoke(image + 0x153c0, state, owner.data() + 0x100, input.dt, input.bypass,
           fp_in.data(), fp_out.data(), &out.mxcsr);
    out.velocity = get<Vec>(state, 0x14);
    out.delta = get<Vec>(state, 0x170);
    out.fp = decode_fp(fp_out.data());
    out.calls = provider.calls;
    out.callback_mxcsr = provider.mxcsr;
    out.callback_fp = provider.fp;
    out.callback_velocity = provider.velocity;
    out.callback_previous = provider.previous;
    put(expected.data() + 0x1b4, 0x14, out.velocity);
    put(expected.data() + 0x1b4, 0x170, out.delta);
    return owner == expected && profile == expected_profile && out.calls == (input.profile[21] == 3 ? 1u : 0u);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && argc != 3) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 3;
    const auto table = get<const BYTE*>(image, 0x3b0a8);
    if (!table || get<const BYTE*>(table, 0x1c) != ngi + 0x240a0 ||
        get<const BYTE*>(table, 0x8c) != ngi + 0x1ca00) return 4;
    if (get<Vec>(image, 0x43b40) != Vec{0, 0, 0x3f800000}) return 5;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 6;
    if (argc == 3 && !std::wcscmp(argv[2], L"--direction-matrix")) {
        DirectionRequest request;
        for (;;) {
            const auto count = std::fread(&request, 1, sizeof(request), stdin);
            if (!count && std::feof(stdin)) break;
            if (count != sizeof(request)) return 7;
            DirectionResponse response{};
            if (!run_direction(image, table, request, response)) return 8;
            if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 9;
        }
        return std::fflush(stdout) == 0 ? 0 : 10;
    }
    if (argc != 2) return 2;
    Request request;
    for (;;) {
        const auto count = std::fread(&request, 1, sizeof(request), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(request)) return 7;
        Response response{};
        if (!run(image, request, response)) return 8;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 9;
    }
    return std::fflush(stdout) == 0 ? 0 : 10;
}
