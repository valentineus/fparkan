#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Registers = std::array<BYTE, 80>;
using Image = std::array<BYTE, 108>;
using Device = std::array<Word, 3>;
static_assert(sizeof(void*) == 4);

template<class T>
static T get(const BYTE* p, unsigned at) {
    T value;
    std::memcpy(&value, p + at, sizeof(value));
    return value;
}

template<class T>
static void put(BYTE* p, unsigned at, const T& value) {
    std::memcpy(p + at, &value, sizeof(value));
}

struct Fp {
    uint16_t control, status, tags, reserved;
    Registers registers;
};

// 1 is message 1, 2 is the bounded bcf0 path, 3 is 2dbd0.
struct Request {
    Word op, argument, enabled, now, elapsed, baseline;
    Word start, clock, duration, old_weight, new_weight, count;
    std::array<Device, 8> devices;
    Word mxcsr;
    uint16_t status, tags;
    Registers registers;
};

struct Response {
    Word enabled, now, elapsed, baseline;
    Word start, clock, duration, old_weight, new_weight;
    std::array<Device, 8> devices;
    Word mxcsr;
    Fp fp;
    Word calls, argument, callback_mxcsr;
    Fp callback_fp;
    Word callback_eax;
};

static_assert(sizeof(Request) == 232);
static_assert(sizeof(Response) == 328);

static Fp decode_fp(const BYTE* image) {
    Fp fp{};
    fp.control = get<uint16_t>(image, 0);
    fp.status = get<uint16_t>(image, 4);
    fp.tags = get<uint16_t>(image, 8);
    fp.registers = get<Registers>(image, 28);
    return fp;
}

// A controlled +0x58 callback records the argument and arithmetic state.
static Word __stdcall record_tick(BYTE* owner, Word argument) {
    auto* response = get<Response*>(owner, 4);
    Image fp{};
    auto* p = fp.data();
    auto* csr = &response->callback_mxcsr;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
        mov eax, csr
        stmxcsr [eax]
    }
    response->callback_fp = decode_fp(fp.data());
    response->argument = argument;
    ++response->calls;
    return 0x12345678;
}

static void __declspec(naked) tick_callback() {
    __asm {
        push dword ptr [esp+4]
        push ecx
        call record_tick
        ret 4
    }
}

static Word __declspec(noinline) invoke(
    const BYTE* method, BYTE* owner, Word argument, Word selector,
    const BYTE* fp_in, BYTE* fp_out, Word* mxcsr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word result;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
        push argument
        mov edx, selector
        mov ecx, owner
        call method
        mov result, eax
        mov eax, fp_out
        fnsave [eax]
        mov eax, mxcsr
        stmxcsr [eax]
        mov eax, context
        fxrstor [eax]
    }
    return result;
}

static bool run(const BYTE* image, const Request& input, Response& out) {
    if (input.op < 1 || input.op > 3 || input.enabled > 255 || input.count > 8
        || (input.mxcsr & ~0xe03fu) != 0x1f80u) return false;
    // The enabled accepted path dereferences the live scene. Restrict it to
    // pairs whose subtraction is provably below one or unordered.
    const bool rejects = input.argument == input.now
        || (input.now == 0 && input.argument <= 0x3f7fffff)
        || (input.argument < input.now && input.now <= 0x7f7fffff);
    if (input.op == 2 && input.enabled && !rejects) return false;

    alignas(16) std::array<BYTE, 0x800> owner;
    owner.fill(0xa5);
    std::array<Word, 0x17> table{};
    table[0x58 / 4] = reinterpret_cast<Word>(&tick_callback);
    std::array<std::array<BYTE, 32>, 8> storage;
    std::array<Word, 8> pointers{};
    for (unsigned i = 0; i < storage.size(); ++i) {
        storage[i].fill(0x5a);
        pointers[i] = reinterpret_cast<Word>(storage[i].data());
        put(storage[i].data(), 0x0c, input.devices[i]);
    }
    if (input.op == 1) {
        put(owner.data(), 0, table.data());
        put(owner.data(), 4, &out);
    }
    if (input.op == 3) {
        put(owner.data(), 0x5bc, pointers.data());
        put(owner.data(), 0x5c0, input.count);
    }
    put(owner.data(), 0xe0, static_cast<BYTE>(input.enabled));
    put(owner.data(), 0xe4, input.now);
    put(owner.data(), 0xe8, input.elapsed);
    put(owner.data(), 0xec, input.baseline);
    put(owner.data(), 0xd8, input.start);
    put(owner.data(), 0xdc, input.clock);
    put(owner.data(), 0xf0, input.duration);
    put(owner.data(), 0xf4, input.old_weight);
    put(owner.data(), 0xf8, input.new_weight);
    auto expected_owner = owner;
    auto expected_storage = storage;

    Image fp_in{}, fp_out{};
    put(fp_in.data(), 0, uint16_t{0x007f});
    put(fp_in.data(), 4, input.status);
    put(fp_in.data(), 8, input.tags);
    put(fp_in.data(), 28, input.registers);
    out.mxcsr = input.mxcsr;
    const Word eax = invoke(image + (input.op == 1 ? 0x7830 : input.op == 2 ? 0xbcf0 : 0x2dbd0),
                            owner.data(), input.argument, input.op == 1 ? 1 : 0,
                            fp_in.data(), fp_out.data(), &out.mxcsr);
    out.fp = decode_fp(fp_out.data());
    out.enabled = get<BYTE>(owner.data(), 0xe0);
    out.now = get<Word>(owner.data(), 0xe4);
    out.elapsed = get<Word>(owner.data(), 0xe8);
    out.baseline = get<Word>(owner.data(), 0xec);
    out.start = get<Word>(owner.data(), 0xd8);
    out.clock = get<Word>(owner.data(), 0xdc);
    out.duration = get<Word>(owner.data(), 0xf0);
    out.old_weight = get<Word>(owner.data(), 0xf4);
    out.new_weight = get<Word>(owner.data(), 0xf8);
    out.callback_eax = input.op == 1 && eax == 0x12345678 ? 1 : 0;
    if (input.op == 1 && (!out.callback_eax || out.calls != 1)) return false;
    if (input.op == 2) {
        put(expected_owner.data(), 0xe4, out.now);
        put(expected_owner.data(), 0xe8, out.elapsed);
        put(expected_owner.data(), 0xec, out.baseline);
        put(expected_owner.data(), 0xd8, out.start);
        put(expected_owner.data(), 0xdc, out.clock);
    }
    for (unsigned i = 0; i < storage.size(); ++i) {
        out.devices[i] = get<Device>(storage[i].data(), 0x0c);
        if (input.op == 3 && i < input.count) {
            put(expected_storage[i].data(), 0x0c, out.devices[i][0]);
            put(expected_storage[i].data(), 0x10, out.devices[i][1]);
        }
    }
    return owner == expected_owner && storage == expected_storage
        && (input.op != 3 || eax == input.count);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 4;
    Request input;
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(input)) return 5;
        Response out{};
        if (!run(image, input, out)) return 6;
        if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 7;
    }
    return std::fflush(stdout) == 0 ? 0 : 8;
}
