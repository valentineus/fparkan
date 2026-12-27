// Build x86 with /std:c++17 /Od /EHsc /W4 /WX /MT. Binary packets use stdin/stdout.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 8>;
constexpr Word max_rows = 12, max_steps = 4;
struct Request { Word marker, count, capacity, steps, fail_mask, actions[max_steps]; Row rows[max_rows]; };
struct Step { Word marker, count, capacity, moved, failed_called, failed_bytes, backing_slots; Row rows[max_rows]; };
struct Response { Step steps[max_steps]; };
struct Queue { Word marker; BYTE* rows; Word count, capacity; };
static_assert(sizeof(void*) == 4 && sizeof(Queue) == 16);
static_assert(sizeof(Request) == 420 && sizeof(Response) == 1648);

using Allocate = BYTE* (__cdecl*)(std::size_t);
using Release = void (__cdecl*)(BYTE*);

static Word failed_called, failed_bytes;
__declspec(noinline) static BYTE* __cdecl fail_allocate(std::size_t bytes) {
    failed_called = 1;
    failed_bytes = static_cast<Word>(bytes);
    return nullptr;
}

// Substitute the allocation call in this oracle process only. The function
// under test still executes its own null-result branch and count stores.
static bool patch_call(BYTE* call, const BYTE* target, const BYTE* expected,
                       std::array<BYTE, 5>& saved, bool install) {
    DWORD protection, ignored;
    if (!VirtualProtect(call, saved.size(), PAGE_EXECUTE_READWRITE, &protection)) return false;
    if (install) {
        std::memcpy(saved.data(), call, saved.size());
        if (saved[0] != 0xe8) {
            VirtualProtect(call, saved.size(), protection, &ignored);
            return false;
        }
        std::int32_t old_displacement;
        std::memcpy(&old_displacement, saved.data() + 1, sizeof(old_displacement));
        const auto old_target = reinterpret_cast<std::uintptr_t>(call + 5) + old_displacement;
        if (old_target != reinterpret_cast<std::uintptr_t>(expected)) {
            VirtualProtect(call, saved.size(), protection, &ignored);
            return false;
        }
        const auto displacement = reinterpret_cast<std::uintptr_t>(target) -
            reinterpret_cast<std::uintptr_t>(call + 5);
        std::memcpy(call + 1, &displacement, sizeof(displacement));
    } else {
        std::memcpy(call, saved.data(), saved.size());
    }
    const bool restored = VirtualProtect(call, saved.size(), protection, &ignored) != 0;
    return FlushInstructionCache(GetCurrentProcess(), call, saved.size()) && restored;
}

static void resize(const BYTE* entry, Queue* queue, Word count) {
    __asm {
        push count
        mov ecx, queue
        call entry
    }
}

static bool run(const BYTE* image, const Request& input, Response& output) {
    if (input.capacity > max_rows || input.count > input.capacity || input.steps > max_steps)
        return false;
    Word count = input.count, capacity = input.capacity, backing = input.capacity;
    for (Word i = 0; i < input.steps; ++i) {
        const Word requested = input.actions[i], next = requested + 1;
        if (next > capacity && !(input.fail_mask & (1u << i))) {
            const Word allocated = (next << 5) / sizeof(Row);
            const Word copied = count & 0x07ffffff;
            // Bound the physical allocation and the original's copy and
            // initialization before invoking the native function.
            if (allocated > max_rows ||
                (static_cast<std::int32_t>(requested) >= 0 && next > allocated) ||
                copied > backing || copied > allocated) return false;
            capacity = next;
            backing = allocated;
        }
        count = requested;
    }
    const auto allocate = reinterpret_cast<Allocate>(image + 0x32ded);
    const auto release = reinterpret_cast<Release>(image + 0x32de2);
    Queue queue{input.marker, nullptr, input.count, input.capacity};
    Word backing_slots = queue.capacity;
    if (queue.capacity) {
        queue.rows = allocate(queue.capacity * sizeof(Row));
        if (!queue.rows) return false;
        std::memcpy(queue.rows, input.rows, queue.capacity * sizeof(Row));
    }
    for (Word i = 0; i < input.steps; ++i) {
        Step& step = output.steps[i];
        const auto old = reinterpret_cast<std::uintptr_t>(queue.rows);
        const Word old_capacity = queue.capacity;
        failed_called = failed_bytes = 0;
        std::array<BYTE, 5> saved{};
        const bool fail = (input.fail_mask & (1u << i)) != 0;
        auto call = const_cast<BYTE*>(image + 0xd47a);
        if (fail && !patch_call(call, reinterpret_cast<const BYTE*>(&fail_allocate),
                                image + 0x32ded, saved, true)) return false;
        resize(image + 0xd460, &queue, input.actions[i]);
        if (fail && !patch_call(call, nullptr, nullptr, saved, false)) return false;
        if (queue.capacity != old_capacity)
            backing_slots = (queue.capacity << 5) / 32;
        if (backing_slots > max_rows || (backing_slots && !queue.rows)) {
            if (queue.rows) release(queue.rows);
            return false;
        }
        step.marker = queue.marker;
        step.count = queue.count;
        step.capacity = queue.capacity;
        step.moved = reinterpret_cast<std::uintptr_t>(queue.rows) != old;
        step.failed_called = failed_called;
        step.failed_bytes = failed_bytes;
        step.backing_slots = backing_slots;
        if (backing_slots) std::memcpy(step.rows, queue.rows, backing_slots * sizeof(Row));
    }
    if (queue.rows) release(queue.rows);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) break;
        Response output{};
        if (size != sizeof(input) || !run(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    return 0;
}
