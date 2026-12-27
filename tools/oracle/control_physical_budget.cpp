// Control.dll +0x2d340 and its +0x2dca0 calls. Device and category slots are
// observed at their ABI boundaries. The original owns all budget arithmetic.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Fpu = std::array<BYTE, 108>;
constexpr Word max_devices = 6, max_events = 96;
struct Request {
    Word count, seconds, rates[max_devices], categories[max_devices];
    Word mutation, mutation_index, replacement, reduced_count, initial_scratch[6];
    Fpu fp;
};
struct Event { Word kind, index, a, b; };
struct Response {
    Word scratch[6], outputs[2], calls, final_count;
    Event events[max_events];
    Fpu fp;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 204 && sizeof(Response) == 1684);
struct Device { const Word* vtable; Word index; };
static const Request* request;
static Response* response;
static BYTE* owner;
static BYTE* image;
static bool mutated;

template<class T> void put(BYTE* memory, unsigned offset, const T& value) {
    std::memcpy(memory + offset, &value, sizeof(value));
}
template<class T> T get(const BYTE* memory, unsigned offset) {
    T value;
    std::memcpy(&value, memory + offset, sizeof(value));
    return value;
}
static void record(Word kind, Word index, Word a, Word b) {
    if (response->calls >= max_events) std::abort();
    response->events[response->calls++] = {kind, index, a, b};
}
static const Word* __cdecl observe_rate(Device* device, Word seconds) {
    record(1, device->index, seconds, 0);
    return &request->rates[device->index];
}
// Return the native 80-bit FLD result without a C++ float-return conversion.
__declspec(naked) void rate_slot() {
    __asm {
        push dword ptr [esp + 4]
        push ecx
        call observe_rate
        add esp, 8
        fld dword ptr [eax]
        ret 4
    }
}
static Word __fastcall category_slot(BYTE* receiver, Word index) {
    if (receiver != owner + 0xc || index >= max_devices) std::abort();
    record(2, index, 0, 0);
    return request->categories[index];
}
static void __fastcall apply_slot(Device* device, void*, Word seconds, Word allocation) {
    record(3, device->index, allocation, seconds);
    if (!mutated) {
        mutated = true;
        if (request->mutation & 1)
            put(image, 0x486cc + (request->mutation_index % 6) * 4, request->replacement);
        if (request->mutation & 2) put(owner, 0x5c0, request->reduced_count);
    }
}

bool run(const Request& in, Response& out) {
    if (in.count > max_devices || get<std::uint16_t>(in.fp.data(), 0) != 0x007f ||
        ((in.mutation & 2) && in.reduced_count > in.count)) return false;
    for (Word i = 0; i < in.count; ++i) if (in.categories[i] >= 6) return false;
    std::array<BYTE, 0x700> storage{};
    std::array<Word, 0x28 / 4> device_table{}, owner_table{};
    std::array<Device, max_devices> devices{};
    std::array<Device*, max_devices> pointers{};
    owner = storage.data(); request = &in; response = &out; mutated = false;
    device_table[0x14 / 4] = reinterpret_cast<Word>(&rate_slot);
    device_table[0x18 / 4] = reinterpret_cast<Word>(&apply_slot);
    owner_table[0x24 / 4] = reinterpret_cast<Word>(&category_slot);
    const Word* category_table = owner_table.data();
    put(owner, 0xc, category_table);
    for (Word i = 0; i < max_devices; ++i) {
        devices[i] = {device_table.data(), i}; pointers[i] = &devices[i];
    }
    Device** table = pointers.data();
    put(owner, 0x5bc, table); put(owner, 0x5c0, in.count);
    std::memcpy(image + 0x486cc, in.initial_scratch, sizeof(in.initial_scratch));
    const BYTE* entry = image + 0x2d340;
    const BYTE* initial_fp = in.fp.data();
    BYTE* final_fp = out.fp.data();
    const Word seconds = in.seconds;
    __asm {
        mov eax, initial_fp
        frstor [eax]
        push seconds
        mov ecx, owner
        call entry
        mov eax, final_fp
        fnsave [eax]
    }
    out.fp[2] = out.fp[3] = out.fp[6] = out.fp[7] = out.fp[10] = out.fp[11] = 0;
    std::memset(out.fp.data() + 12, 0, 16);
    std::memcpy(out.scratch, image + 0x486cc, sizeof(out.scratch));
    out.outputs[0] = get<Word>(owner, 0x5dc);
    out.outputs[1] = get<Word>(owner, 0x5e0);
    out.final_count = get<Word>(owner, 0x5c0);
    return true;
}
} // namespace

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request in;
        const auto n = std::fread(&in, 1, sizeof(in), stdin);
        if (!n && std::feof(stdin)) return 0;
        Response out{};
        if (n != sizeof(in) || !run(in, out) || std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
}
