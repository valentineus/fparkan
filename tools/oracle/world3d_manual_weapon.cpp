// World3D.dll RVA 0xfb40, class-2 SELECT and MODE.
// Build from an x86 Native Tools prompt at the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/world3d_manual_weapon.obj tools/oracle/world3d_manual_weapon.cpp /link /OUT:target/oracle/world3d_manual_weapon.exe
// Pass the GOG World3D.dll path and --batch.

#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Dispatch = void (__stdcall*)(void*, void*);
constexpr unsigned max_rows = 8, max_commands = 6, max_events = 40;
constexpr unsigned manager_bytes = 0x58 + 4 * max_rows + 16;
using Manager = std::array<BYTE, manager_bytes>;
using RowBytes = std::array<BYTE, 4 * max_rows>;

template<typename T> T read(const void* memory, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(memory) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* memory, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(memory) + offset, &value, sizeof(T));
}

struct Command {
    Word operation, ordinal, mode, repeat, active;
};

struct BatchInput {
    Word row_count;
    std::array<Word, max_rows> tags;
    Manager manager;
    Word read_success, set_reply, command_count;
    std::array<Command, max_commands> commands;
};

struct Event {
    Word kind, first, second, result, active;
    RowBytes rows;
};

struct CommandOutput {
    Manager manager;
    Word active, event_count;
    std::array<Event, max_events> events;
};

using BatchOutput = std::array<CommandOutput, max_commands>;
static_assert(sizeof(BatchInput) == 304);
static_assert(sizeof(Event) == 52);
static_assert(sizeof(CommandOutput) == 2224);
static_assert(sizeof(BatchOutput) == 13344);

struct Control {
    const void** vtable;
    const BatchInput* input;
    Manager* manager;
    BYTE* action;
    CommandOutput* output;
    std::array<Word, 3> payload{0x12345678, 0x87654321, 0x80000000};
    bool overflow{};
};

void record(Control* control, Word kind, Word first, Word second, Word result) {
    auto& output = *control->output;
    if (output.event_count == max_events) {
        control->overflow = true;
        return;
    }
    auto& event = output.events[output.event_count++];
    event.kind = kind;
    event.first = first;
    event.second = second;
    event.result = result;
    event.active = read<Word>(control->action, 0x80);
    std::memcpy(event.rows.data(), control->manager->data() + 0x58, event.rows.size());
}

const Word* __stdcall read_property(Control* control, Word row, Word selector, const Word** out) {
    const bool success = control->input->read_success != 0 && row < control->input->row_count;
    if (success) *out = control->payload.data();
    record(control, 2, row, selector, success ? 1 : 0);
    return success ? control->payload.data() : nullptr;
}

Word __stdcall set_mode(Control* control, Word row, Word mode) {
    const Word result = control->input->set_reply;
    record(control, 3, row, mode, result);
    return result;
}

Word __stdcall find(Control* control, Word start, Word tag) {
    Word result = 0xffffffff;
    for (Word row = start; row < control->input->row_count; ++row) {
        if (control->input->tags[row] == tag) {
            result = row;
            break;
        }
    }
    record(control, 1, start, tag, result);
    return result;
}

bool run_case(BYTE* world, const BatchInput& input, BatchOutput& output) {
    if (input.row_count > max_rows || input.command_count == 0 || input.command_count > max_commands ||
        read<Word>(input.manager.data(), 0x0c) != 0 || input.manager[0x32] == 0) return false;
    for (unsigned index = 0; index < input.command_count; ++index) {
        const auto op = input.commands[index].operation;
        if (op != 1 && op != 13) return false;
    }
    std::array<const void*, 10> methods{};
    methods[0x0c / 4] = reinterpret_cast<const void*>(read_property);
    methods[0x18 / 4] = reinterpret_cast<const void*>(set_mode);
    methods[0x24 / 4] = reinterpret_cast<const void*>(find);
    Manager manager = input.manager;
    alignas(16) std::array<BYTE, 0x88> action{};
    Control control{methods.data(), &input, &manager, action.data(), nullptr};
    write(manager.data(), 0x0c, &control);
    const auto dispatch = reinterpret_cast<Dispatch>(world + 0xfb40);
    for (unsigned index = 0; index < input.command_count; ++index) {
        const auto& request = input.commands[index];
        action.fill(0);
        write(action.data(), 0, Word{1});
        write(action.data(), 0x64, Word{2});
        write(action.data(), 0x68, request.operation);
        write(action.data(), 0x70, request.ordinal);
        write(action.data(), 0x74, request.mode);
        write(action.data(), 0x7c, request.repeat);
        write(action.data(), 0x80, request.active);
        auto& result = output[index];
        control.output = &result;
        dispatch(manager.data(), action.data());
        if (control.overflow || read<Control*>(manager.data(), 0x0c) != &control) return false;
        result.manager = manager;
        write(result.manager.data(), 0x0c, Word{0});
        result.active = read<Word>(action.data(), 0x80);
    }
    return true;
}

int run_batch(BYTE* world) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    BatchInput input;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 5;
        if (bytes != sizeof(input)) return 6;
        BatchOutput output{};
        if (!run_case(world, input, output)) return 7;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--batch") != 0) return 1;
    const auto library = map_gog_image(argv[1], 208896, {
        0x17, 0xe4, 0xa3, 0x08, 0x9b, 0x25, 0x83, 0xa8,
        0xcf, 0x23, 0x56, 0xc9, 0xdb, 0x03, 0x90, 0xb1,
        0xab, 0xa1, 0x38, 0x35, 0x6a, 0x09, 0x13, 0x0d,
        0x79, 0xb4, 0xe7, 0xe4, 0x79, 0x1d, 0xa6, 0x1e,
    });
    if (!library) return 2;
    return run_batch(reinterpret_cast<BYTE*>(library));
}
