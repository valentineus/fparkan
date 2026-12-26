// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the SHA-checked Control.dll and optionally --resize-vectors.
// Fixed-size binary packets use stdin/stdout in both modes.
#include "gog_camera.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<BYTE, 0x88>;
constexpr unsigned max_rows = 12, max_steps = 4;
struct Request {
    Word kind, marker, count, capacity, steps;
    Row initial[max_rows], source[max_steps];
};
struct ResizeRequest {
    Request records;
    Word actions[max_steps]; // 0xffffffff appends the matching source; else resize.
};
struct Step {
    Word index, marker, count, capacity, moved, known_rows, source_unchanged;
    Row rows[max_rows];
};
struct Response { Step steps[max_steps]; };
struct Queue { Word marker; BYTE* rows; Word count, capacity; };
static_assert(sizeof(void*) == 4 && sizeof(Queue) == 16);
static_assert(sizeof(Request) == 2196 && sizeof(Response) == 6640);
static_assert(sizeof(ResizeRequest) == 2212);
using Allocate = BYTE* (__cdecl*)(std::size_t);
using Release = void (__cdecl*)(BYTE*);

static Word append(const BYTE* entry, Queue* queue, const BYTE* source) {
    Word result;
    __asm {
        push source
        mov ecx, queue
        call entry
        mov result, eax
    }
    return result;
}

static void resize_motion(const BYTE* entry, Queue* queue, Word count) {
    __asm {
        push count
        mov ecx, queue
        call entry
    }
}

// The disassembly leaves these bytes uninitialized on a fresh allocation.
// Only those bytes are normalized. Copied rows and preexisting slots are full.
static bool written(Word kind, unsigned offset) {
    if (kind == 0) return offset < 0x24 || (offset >= 0x64 && offset < 0x69) ||
        (offset >= 0x6c && offset < 0x88);
    return offset < 0x18 || (offset >= 0x1c && offset < 0x48);
}

static bool run(const BYTE* image, const Request& input, Response& output) {
    if (input.kind > 1 || input.capacity > max_rows || input.count > input.capacity ||
        input.steps > max_steps) return false;
    Word count = input.count, capacity = input.capacity;
    for (Word i = 0; i < input.steps; ++i) {
        if (count + 2 > capacity) capacity = count + 2;
        ++count;
        if (capacity > max_rows) return false;
    }
    const Word stride = input.kind ? 0x48 : 0x88;
    const Word rva = input.kind ? 0x11c60 : 0x11b50;
    const auto allocate = reinterpret_cast<Allocate>(image + 0x32ded);
    const auto release = reinterpret_cast<Release>(image + 0x32de2);
    Queue queue{input.marker, nullptr, input.count, input.capacity};
    if (queue.capacity) {
        queue.rows = allocate(queue.capacity * stride);
        if (!queue.rows) return false;
        for (Word i = 0; i < queue.capacity; ++i)
            std::memcpy(queue.rows + i * stride, input.initial[i].data(), stride);
    }
    Word complete = queue.capacity;
    bool valid = true;
    for (Word i = 0; i < input.steps && valid; ++i) {
        Step& step = output.steps[i];
        const auto old_address = reinterpret_cast<std::uintptr_t>(queue.rows);
        const Word old_count = queue.count;
        const Row source_before = input.source[i];
        step.index = append(image + rva, &queue, input.source[i].data());
        step.marker = queue.marker; step.count = queue.count; step.capacity = queue.capacity;
        step.moved = reinterpret_cast<std::uintptr_t>(queue.rows) != old_address;
        step.source_unchanged = std::memcmp(&source_before, &input.source[i], sizeof(Row)) == 0;
        if (queue.capacity > max_rows || queue.count > queue.capacity ||
            (queue.capacity && !queue.rows)) { valid = false; break; }
        if (step.moved) complete = old_count;
        complete = (std::max)(complete, old_count + 1);
        step.known_rows = complete;
        for (Word row = 0; row < queue.capacity; ++row)
            for (Word byte = 0; byte < stride; ++byte)
                if (row < complete || written(input.kind, byte))
                    step.rows[row][byte] = queue.rows[row * stride + byte];
    }
    if (queue.rows) release(queue.rows);
    return valid;
}

static bool run_resize(const BYTE* image, const ResizeRequest& input, Response& output) {
    constexpr Word append_action = 0xffffffff;
    constexpr Word stride = 0x88;
    const Request& records = input.records;
    if (records.kind != 0 || records.capacity > max_rows ||
        records.count > records.capacity || records.steps > max_steps) return false;
    Word count = records.count, capacity = records.capacity;
    for (Word i = 0; i < records.steps; ++i) {
        const Word action = input.actions[i];
        if (action != append_action && action >= max_rows) return false;
        count = action == append_action ? count + 1 : action;
        capacity = (std::max)(capacity, count + 1);
        if (capacity > max_rows) return false;
    }
    const auto allocate = reinterpret_cast<Allocate>(image + 0x32ded);
    const auto release = reinterpret_cast<Release>(image + 0x32de2);
    Queue queue{records.marker, nullptr, records.count, records.capacity};
    if (queue.capacity) {
        queue.rows = allocate(queue.capacity * stride);
        if (!queue.rows) return false;
        for (Word i = 0; i < queue.capacity; ++i)
            std::memcpy(queue.rows + i * stride, records.initial[i].data(), stride);
    }
    Word known = (1u << queue.capacity) - 1;
    bool valid = true;
    for (Word i = 0; i < records.steps && valid; ++i) {
        Step& step = output.steps[i];
        const auto old_address = reinterpret_cast<std::uintptr_t>(queue.rows);
        const Word old_count = queue.count;
        const Word action = input.actions[i];
        const Row source_before = records.source[i];
        if (action == append_action) {
            step.index = append(image + 0x11b50, &queue, records.source[i].data());
        } else {
            resize_motion(image + 0x11dd0, &queue, action);
            step.index = append_action;
        }
        step.marker = queue.marker;
        step.count = queue.count;
        step.capacity = queue.capacity;
        step.moved = reinterpret_cast<std::uintptr_t>(queue.rows) != old_address;
        step.source_unchanged = source_before == records.source[i];
        if (queue.capacity > max_rows || queue.count > queue.capacity ||
            (queue.capacity && !queue.rows)) { valid = false; break; }
        if (step.moved) known &= (1u << old_count) - 1;
        if (action == append_action) known |= 1u << old_count;
        step.known_rows = known;
        for (Word row = 0; row < queue.capacity; ++row)
            for (Word byte = 0; byte < stride; ++byte)
                if ((known & (1u << row)) || written(0, byte))
                    step.rows[row][byte] = queue.rows[row * stride + byte];
    }
    if (queue.rows) release(queue.rows);
    return valid;
}

template<typename Input, typename Run>
static int compare_packets(const BYTE* image, Run call) {
    for (;;) {
        Input input;
        const size_t size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) break;
        Response output{};
        if (size != sizeof(input) || !call(image, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    return 0;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && !(argc == 3 && std::wcscmp(argv[2], L"--resize-vectors") == 0)) return 2;
    const auto image = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    if (argc == 3) return compare_packets<ResizeRequest>(image, run_resize);
    return compare_packets<Request>(image, run);
}
