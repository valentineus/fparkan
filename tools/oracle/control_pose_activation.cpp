// Standalone Control.dll activation leaves, using their regular x86 ABIs.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Words3 = std::array<Word, 3>;
using Fpu = std::array<BYTE, 108>;
using PhysicalRows = std::array<std::array<Word, 11>, 4>;
using HistoryWords = std::array<Word, 16>;

struct ScaleRequest {
    Words3 before, supplied;
    Word product, count;
    PhysicalRows rows;
    Words3 metrics;
    Fpu fp;
};
struct ScaleResponse {
    Words3 after;
    Word product, count;
    PhysicalRows rows;
    Words3 metrics;
    Word calls;
    Words3 getter_input;
    Fpu fp;
};
struct HistoryRequest {
    Word requested, length, capacity, reserved;
    HistoryWords words;
};
struct HistoryResponse {
    Word length, capacity, allocated, changed, reserved, defined;
    HistoryWords words;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(ScaleRequest) == 328 && sizeof(ScaleResponse) == 332);
static_assert(offsetof(ScaleRequest, rows) == 32 && offsetof(ScaleRequest, fp) == 220);
static_assert(offsetof(ScaleResponse, rows) == 20 && offsetof(ScaleResponse, fp) == 224);
static_assert(sizeof(HistoryRequest) == 80 && sizeof(HistoryResponse) == 88);

template<class T>
static void put(BYTE* storage, unsigned offset, const T& value) {
    std::memcpy(storage + offset, &value, sizeof(value));
}
template<class T>
static T get(const BYTE* storage, unsigned offset) {
    T value;
    std::memcpy(&value, storage + offset, sizeof(value));
    return value;
}

struct ScaleReceiver {
    const Word* vtable;
    const ScaleRequest* input;
    ScaleResponse* output;
    Words3* expected_output;
};

static Word __stdcall fetch_scale(ScaleReceiver* receiver, Words3* output) {
    if (output != receiver->expected_output) return 0;
    ++receiver->output->calls;
    receiver->output->getter_input = *output;
    *output = receiver->input->supplied;
    return (*output)[2];
}

static bool compare_scale(BYTE* control, const ScaleRequest& input, ScaleResponse& out) {
    if (input.count > input.rows.size() || get<uint16_t>(input.fp.data(), 0) != 0x007f) return false;
    std::array<BYTE, 0x670> owner{};
    std::array<Word, 0x38 / 4 + 1> vtable{};
    vtable[0x38 / 4] = reinterpret_cast<Word>(fetch_scale);
    ScaleReceiver receiver{vtable.data(), &input, &out,
                           reinterpret_cast<Words3*>(owner.data() + 0x53c)};
    auto rows = input.rows;
    put(owner.data(), 0x24, &receiver);
    put(owner.data(), 0x53c, input.before);
    put(owner.data(), 0x548, input.product);
    put(owner.data(), 0x55c, rows.data());
    put(owner.data(), 0x560, input.count);
    put(owner.data(), 0x590, input.metrics[0]);
    put(owner.data(), 0x58c, input.metrics[1]);
    put(owner.data(), 0x594, input.metrics[2]);
    const auto* initial_fp = input.fp.data();
    auto* final_fp = out.fp.data();
    __asm {
        mov eax, initial_fp
        frstor [eax]
    }
    using Call = void (__fastcall*)(BYTE*);
    reinterpret_cast<Call>(control + 0x9ee0)(owner.data());
    __asm {
        mov eax, final_fp
        fnsave [eax]
    }
    out.after = get<Words3>(owner.data(), 0x53c);
    out.product = get<Word>(owner.data(), 0x548);
    out.count = get<Word>(owner.data(), 0x560);
    out.rows = rows;
    out.metrics = {get<Word>(owner.data(), 0x590), get<Word>(owner.data(), 0x58c),
                   get<Word>(owner.data(), 0x594)};
    return out.calls == 1 && out.count == input.count;
}

static bool compare_history(BYTE* control, const HistoryRequest& input, HistoryResponse& out) {
    if (input.requested >= 16 || input.length > input.capacity || input.capacity > 16) return false;
    using Allocate = void* (__cdecl*)(size_t);
    using Release = void (__cdecl*)(void*);
    const auto allocate = reinterpret_cast<Allocate>(control + 0x32ded);
    const auto release = reinterpret_cast<Release>(control + 0x32de2);
    struct Queue {
        Word reserved;
        Word* data;
        Word length, capacity;
    } queue{input.reserved, nullptr, input.length, input.capacity};
    static_assert(sizeof(Queue) == 16 && offsetof(Queue, data) == 4);
    if (input.capacity) {
        queue.data = static_cast<Word*>(allocate(input.capacity * sizeof(Word)));
        if (!queue.data) return false;
        std::memcpy(queue.data, input.words.data(), input.capacity * sizeof(Word));
    }
    const auto previous_address = reinterpret_cast<uintptr_t>(queue.data);
    using Resize = void (__fastcall*)(Queue*, Word, Word);
    reinterpret_cast<Resize>(control + 0x05b40)(&queue, 0, input.requested);
    out.length = queue.length;
    out.capacity = queue.capacity;
    out.allocated = queue.data != nullptr;
    out.changed = reinterpret_cast<uintptr_t>(queue.data) != previous_address;
    out.reserved = queue.reserved;
    out.defined = out.changed ? input.length : input.capacity;
    if (out.defined && queue.data) {
        std::memcpy(out.words.data(), queue.data, out.defined * sizeof(Word));
    }
    if (queue.data) release(queue.data);
    return true;
}

static bool compare_fallback(BYTE* control, const Word& fill, std::array<Word, 47>& out) {
    out.fill(fill);
    using Initialize = void (__fastcall*)(Word*);
    reinterpret_cast<Initialize>(control + 0x01220)(out.data());
    return true;
}

template<class Request, class Response>
static int serve(BYTE* control, bool (*compare)(BYTE*, const Request&, Response&)) {
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!compare(control, input, output)) return 6;
        const Word returned = 0;
        if (std::fwrite(&returned, 1, sizeof(returned), stdout) != sizeof(returned) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!mesh || !control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    if (std::wcscmp(argv[2], L"scale") == 0) return serve(control, compare_scale);
    if (std::wcscmp(argv[2], L"history") == 0) return serve(control, compare_history);
    if (std::wcscmp(argv[2], L"fallback") == 0) return serve(control, compare_fallback);
    return 2;
}
