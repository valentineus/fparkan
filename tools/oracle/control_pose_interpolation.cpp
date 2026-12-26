#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

// Direct Control.dll 0x15a50 oracle. Binary requests and replies are fixed
// size. The callback is a separate host object with its own vtable.
using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Quat = std::array<Word, 4>;
using Matrix = std::array<Word, 16>;
using Registers = std::array<unsigned char, 80>;
static_assert(sizeof(void*) == 4);

template<class T>
static void store(BYTE* base, unsigned offset, const T& value) {
    std::memcpy(base + offset, &value, sizeof(value));
}

template<class T>
static T load(const BYTE* base, unsigned offset) {
    T value;
    std::memcpy(&value, base + offset, sizeof(value));
    return value;
}

struct Request {
    Word flags, alpha, weight, cell, mxcsr;
    uint16_t status, tags;
    Registers registers;
    Quat relative, previous, current;
    Matrix prior, base, published;
    Vec old_pivot, new_pivot, scene_pivot;
};

struct Response {
    Matrix published;
    Word cell, mxcsr;
    uint16_t control, status, tags, calls;
    Registers registers;
    uint16_t pivot_status, pivot_tags;
};

static_assert(sizeof(Request) == 380);
static_assert(sizeof(Response) == 164);

struct Provider { const Word* vtable; };
static Provider provider;
static const Request* request;
static Word callback_count;
static uint16_t pivot_status, pivot_tags;
static bool call_valid;

static void __stdcall query_pivot(const Provider* self, Word selector, Vec* out) {
    std::array<BYTE, 28> env;
    __asm { fnstenv env }
    __asm { fldenv env }
    pivot_status = load<uint16_t>(env.data(), 4);
    pivot_tags = load<uint16_t>(env.data(), 8);
    const Vec zero{};
    call_valid = (callback_count == 0 && self == &provider && selector == 0 && out && *out == zero);
    ++callback_count;
    if (out) *out = request->scene_pivot;
}

static void __declspec(noinline) direct_call(
    const BYTE* function, BYTE* self, BYTE* state, Word alpha, Word weight,
    const BYTE* input, BYTE* output, Word* csr
) {
    __asm {
        mov edx, input
        frstor [edx]
        mov edx, csr
        ldmxcsr [edx]
        push weight
        push alpha
        push state
        mov ecx, self
        call function
        mov edx, output
        fnsave [edx]
        mov edx, csr
        stmxcsr [edx]
    }
}

static bool run(const BYTE* control, BYTE* ngi, const Request& in, Response& out) {
    alignas(16) std::array<BYTE, 0x330> owner;
    owner.fill(0xa5);
    store(owner.data(), 0x104, in.flags);
    store(owner.data(), 0x168, in.old_pivot);
    store(owner.data(), 0x184, in.new_pivot);
    store(owner.data(), 0x1b4, &provider);
    store(owner.data(), 0x1b8, owner.data());
    store(owner.data(), 0x20c, in.relative);
    store(owner.data(), 0x234, in.previous);
    store(owner.data(), 0x244, in.current);
    store(owner.data(), 0x264, in.prior);
    store(owner.data(), 0x2a4, in.base);
    store(owner.data(), 0x2e4, in.published);
    auto expected_unchanged = owner;

    alignas(16) std::array<BYTE, 108> x87_in{}, x87_out{};
    store(x87_in.data(), 0, uint16_t{0x007f});
    store(x87_in.data(), 4, in.status);
    store(x87_in.data(), 8, in.tags);
    store(x87_in.data(), 28, in.registers);
    if ((in.mxcsr & ~0x3f) != 0x1f80 && (in.mxcsr & ~0x3f) != 0x9f80) return false;

    request = &in;
    callback_count = 0;
    pivot_status = 0;
    pivot_tags = 0;
    call_valid = true;
    out.mxcsr = in.mxcsr;
    store(ngi, 0x3722c, in.cell);
    direct_call(control + 0x15a50, owner.data() + 0x1b4, owner.data() + 0x100,
                in.alpha, in.weight, x87_in.data(), x87_out.data(), &out.mxcsr);
    out.published = load<Matrix>(owner.data(), 0x2e4);
    out.cell = load<Word>(ngi, 0x3722c);
    out.control = load<uint16_t>(x87_out.data(), 0);
    out.status = load<uint16_t>(x87_out.data(), 4);
    out.tags = load<uint16_t>(x87_out.data(), 8);
    out.registers = load<Registers>(x87_out.data(), 28);
    out.calls = static_cast<uint16_t>(callback_count);
    out.pivot_status = pivot_status;
    out.pivot_tags = pivot_tags;
    store(expected_unchanged.data(), 0x2e4, out.published);
    return call_valid && callback_count == static_cast<Word>((in.flags & 0x10000) == 0) && owner == expected_unchanged;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto control = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control || !ngi) return 3;
    const auto table = load<const BYTE*>(control, 0x3b0a8);
    if (!table) return 4;
    struct Slot { unsigned offset; Word rva; };
    constexpr Slot slots[] = {{0x10, 0x1c540}, {0x1c, 0x240a0},
                              {0x3c, 0x17d70}, {0x44, 0x15d80}};
    for (const auto slot : slots)
        if (load<Word>(table, slot.offset) != reinterpret_cast<Word>(ngi) + slot.rva) return 4;
    std::array<Word, 33> callback_table{};
    callback_table[0x80 / 4] = reinterpret_cast<Word>(&query_pivot);
    provider.vtable = callback_table.data();
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 5;
    Request input;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) break;
        if (bytes != sizeof(input)) return 6;
        Response response{};
        if (!run(control, ngi, input, response)) return 7;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
