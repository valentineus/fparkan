// Control.dll +0xbcf0, with the two calls after +0xc7d8 observed at their
// boundaries. Stop before +0xc80e and retain the original scheduling code.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdlib>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Fpu = std::array<BYTE, 108>;
struct Request {
    Word old_now, now, baseline, outstanding, interval;
    Word rng[3], mutation, replacement_now, replacement_rng;
    Fpu fp;
};
struct Response {
    Word now, elapsed, baseline, rng[3], calls, seconds[2];
    Fpu fp;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 152 && sizeof(Response) == 144);
static BYTE* owner;
static BYTE* image;
static const Request* request;
static Response* response;
static BYTE* finish_address;
static void* index_receiver;

template<class T> void put(BYTE* memory, unsigned offset, const T& value) {
    std::memcpy(memory + offset, &value, sizeof(value));
}
template<class T> T get(const BYTE* memory, unsigned offset) {
    T value;
    std::memcpy(&value, memory + offset, sizeof(value));
    return value;
}

static void* __fastcall query_root(void*, void*, void*) { return index_receiver; }
static Word __fastcall query_index(void*, void*) { return 0xffffffff; }
static Word __fastcall query_scene(void*, void*, void*) {
    put(owner, 0xd4, request->outstanding);
    return 1;
}
static void __fastcall record_first(BYTE* receiver, void*, Word seconds) {
    if (receiver != owner || response->calls != 0) std::abort();
    response->seconds[response->calls++] = seconds;
    if (request->mutation & 1) {
        put(owner, 0xe4, request->replacement_now);
        put(image, 0x43228, request->replacement_rng);
    }
}
static void __fastcall record_second(BYTE* receiver, void*, Word seconds) {
    if (receiver != owner || response->calls != 1) std::abort();
    response->seconds[response->calls++] = seconds;
    if (request->mutation & 2) put(owner, 0xe4, request->replacement_now);
}

__declspec(naked) void finish_schedule() {
    __asm {
        pop edi
        pop esi
        pop ebx
        jmp dword ptr [finish_address]
    }
}

struct Patch {
    BYTE* address{};
    std::array<BYTE, 5> original{};
    bool install(BYTE* at, const void* target, const BYTE* expected) {
        DWORD protection, ignored;
        if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
        std::memcpy(original.data(), at, 5);
        bool valid = true;
        if (expected) {
            std::int32_t displacement;
            std::memcpy(&displacement, at + 1, 4);
            valid = at[0] == 0xe8 && at + 5 + displacement == expected;
        }
        if (valid) {
            const auto displacement = reinterpret_cast<std::uintptr_t>(target) -
                                      reinterpret_cast<std::uintptr_t>(at + 5);
            at[0] = expected ? 0xe8 : 0xe9;
            std::memcpy(at + 1, &displacement, 4);
            address = at;
        }
        VirtualProtect(at, 5, protection, &ignored);
        FlushInstructionCache(GetCurrentProcess(), at, 5);
        return valid;
    }
    ~Patch() {
        if (!address) return;
        DWORD protection, ignored;
        if (!VirtualProtect(address, 5, PAGE_EXECUTE_READWRITE, &protection)) std::abort();
        std::memcpy(address, original.data(), 5);
        VirtualProtect(address, 5, protection, &ignored);
        FlushInstructionCache(GetCurrentProcess(), address, 5);
    }
};

bool run(const Request& in, Response& out) {
    // The original entry first requires a positive clock delta of at least 1.
    // Check the packet before entering the original and its unprepared paths.
    if (get<std::uint16_t>(in.fp.data(), 0) != 0x007f ||
        (in.old_now & 0x80000000u) || (in.now & 0x80000000u) ||
        (in.old_now & 0x7f800000u) == 0x7f800000u ||
        (in.now & 0x7f800000u) == 0x7f800000u) return false;
    float old_now, now_float;
    std::memcpy(&old_now, &in.old_now, sizeof(old_now));
    std::memcpy(&now_float, &in.now, sizeof(now_float));
    if (static_cast<double>(now_float) - static_cast<double>(old_now) < 1.0) return false;
    std::array<BYTE, 0x700> storage{};
    owner = storage.data(); request = &in; response = &out;
    std::array<Word, 0x94 / 4> root_table{}, scene_table{}, index_table{};
    struct Receiver { const Word* table; } scene{scene_table.data()}, index{index_table.data()},
        root{root_table.data()};
    root_table[0x90 / 4] = reinterpret_cast<Word>(query_root);
    scene_table[0x0c / 4] = reinterpret_cast<Word>(query_scene);
    index_table[0x30 / 4] = reinterpret_cast<Word>(query_index);
    // +0x90 returns the index receiver, while +0x1c uses the scene receiver.
    index_receiver = &index;
    put(owner, 0x40, &root); put(owner, 0x1c, &scene);
    // Mode 10 reaches +0xc74a directly after the scene query. Other modes
    // first execute the physical-step path, which this fixture does not test.
    put(owner, 0x50, Word{10}); put(owner, 0xe0, BYTE{1});
    put(owner, 0xe4, in.old_now); put(owner, 0xec, in.baseline);
    put(image, 0x42480, in.interval);
    std::memcpy(image + 0x43228, in.rng, sizeof(in.rng));
    const BYTE* entry = image + 0xbcf0;
    const BYTE* initial_fp = in.fp.data();
    BYTE* final_fp = out.fp.data();
    const Word now = in.now;
    __asm {
        mov eax, initial_fp
        frstor [eax]
        push now
        mov ecx, owner
        call entry
        mov eax, final_fp
        fnsave [eax]
    }
    // The comparison uses the x87 control, status, tags and register bytes.
    // Native instruction/data pointers and reserved words depend on placement.
    out.fp[2] = out.fp[3] = out.fp[6] = out.fp[7] = out.fp[10] = out.fp[11] = 0;
    std::memset(out.fp.data() + 12, 0, 16);
    out.now = get<Word>(owner, 0xe4); out.elapsed = get<Word>(owner, 0xe8);
    out.baseline = get<Word>(owner, 0xec);
    std::memcpy(out.rng, image + 0x43228, sizeof(out.rng));
    return out.calls == 0 || out.calls == 2;
}
} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    finish_address = image + 0xc97c;
    Patch first, second, finish;
    if (!first.install(image + 0xc7f5, reinterpret_cast<const void*>(record_first), image + 0x12a40) ||
        !second.install(image + 0xc7fd, reinterpret_cast<const void*>(record_second), image + 0x2d340) ||
        !finish.install(image + 0xc80e, reinterpret_cast<const void*>(finish_schedule), nullptr)) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        Request in;
        const auto n = std::fread(&in, 1, sizeof(in), stdin);
        if (!n && std::feof(stdin)) return 0;
        Response out{};
        if (n != sizeof(in) || !run(in, out) || std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 6;
    }
}
