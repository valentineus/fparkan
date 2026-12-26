// Native witnesses for iron3d.dll 0x75440, Wizard.dll 0x2070/0x3890,
// and World3D.dll 0xed20/0xf000.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/manual_policy.obj tools/oracle/manual_policy.cpp /link /OUT:target/oracle/manual_policy.exe
// --owner <iron3d.dll>, --wizard <Wizard.dll> <Control.dll>, or --world <World3D.dll>.
// Stdin and stdout contain fixed-size little-endian packets.

#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
constexpr Word none = 0xffffffff;
constexpr unsigned max_rows = 4, max_steps = 3, max_events = 64;

template<typename T> T read(const void* p, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(p) + offset, sizeof(T));
    return value;
}
template<typename T> void write(void* p, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(p) + offset, &value, sizeof(T));
}

struct OwnerRequest {
    Word kind, mode, request, status;
    Word mutation_index, mutation_mask, mutation_kind, mutation_mode, mutation_status;
};
struct OwnerEvent {
    Word type, a, b, c, kind, mode, status;
};
struct OwnerReply {
    std::array<BYTE, 0xc0> context;
    Word count;
    std::array<OwnerEvent, 8> events;
};
static_assert(sizeof(OwnerRequest) == 36);
static_assert(sizeof(OwnerEvent) == 28);
static_assert(sizeof(OwnerReply) == 420);

struct OwnerRun {
    const OwnerRequest* input;
    OwnerReply* output;
    std::array<BYTE, 0xc0> context{};
    bool overflow{};
    void record(Word type, Word a, Word b, Word c) {
        const Word index = output->count++;
        if (index >= output->events.size()) { overflow = true; return; }
        output->events[index] = {type, a, b, c, read<Word>(context.data(), 0x2c),
            read<Word>(context.data(), 0x9c), read<BYTE>(context.data(), 0xa2)};
        if (index == input->mutation_index) {
            if (input->mutation_mask & 1) write(context.data(), 0x9c, input->mutation_mode);
            if (input->mutation_mask & 2) write(context.data(), 0x2c, input->mutation_kind);
            if (input->mutation_mask & 4) write(context.data(), 0xa2, static_cast<BYTE>(input->mutation_status));
        }
    }
};
OwnerRun* owner_run;
void __stdcall owner_policy(void*, Word mask, Word policy) { owner_run->record(1, mask, policy, 0); }
Word __stdcall owner_actor(void*, Word group, Word selector, Word value) {
    owner_run->record(2, group, selector, value);
    return 0;
}
Word __stdcall owner_io(void*, Word command, const Word* value) {
    owner_run->record(3, command, *value, 0);
    return 0;
}
bool run_owner(const BYTE* iron, const OwnerRequest& input, OwnerReply& output) {
    std::array<const void*, 10> wizard_methods{};
    std::array<const void*, 14> actor_methods{};
    std::array<const void*, 7> io_methods{};
    wizard_methods[0x24 / 4] = reinterpret_cast<const void*>(owner_policy);
    actor_methods[0x34 / 4] = reinterpret_cast<const void*>(owner_actor);
    io_methods[0x18 / 4] = reinterpret_cast<const void*>(owner_io);
    const void* wizard = wizard_methods.data();
    const void* actor = actor_methods.data();
    const void* io = io_methods.data();
    OwnerRun run{&input, &output};
    run.context.fill(0xa5);
    write(run.context.data(), 0x2c, input.kind);
    write(run.context.data(), 0x3c, &actor);
    write(run.context.data(), 0x48, &io);
    write(run.context.data(), 0x54, &wizard);
    write(run.context.data(), 0x9c, input.mode);
    write(run.context.data(), 0xa2, static_cast<BYTE>(input.status));
    owner_run = &run;
    using Apply = void (__thiscall*)(void*, Word);
    reinterpret_cast<Apply>(const_cast<BYTE*>(iron) + 0x75440)(run.context.data(), input.request);
    owner_run = nullptr;
    write(run.context.data(), 0x3c, Word{0});
    write(run.context.data(), 0x48, Word{0});
    write(run.context.data(), 0x54, Word{0});
    output.context = run.context;
    return !run.overflow;
}

struct WizardState {
    std::array<Word, 8> words;
    Word word_50, motion_track, enabled, gate, mirror, behavior;
};
struct WizardStep { Word entry, mask, policy; };
struct WizardRequest {
    WizardState state;
    Word provider, manual, count, source;
    std::array<Word, max_rows> tags, categories;
    Word steps;
    std::array<WizardStep, max_steps> step;
};
struct WizardEvent {
    Word type, row, value;
    WizardState state;
};
struct WizardReplyStep {
    WizardState state;
    Word count;
    std::array<WizardEvent, max_events> events;
};
using WizardReply = std::array<WizardReplyStep, max_steps>;
static_assert(sizeof(WizardState) == 56);
static_assert(sizeof(WizardRequest) == 144);
static_assert(sizeof(WizardEvent) == 68);
static_assert(sizeof(WizardReply) == 13236);

struct WizardRun {
    const WizardRequest* input;
    WizardReplyStep* output{};
    std::array<BYTE, 0x224> wizard{};
    bool overflow{};
    WizardState state() const {
        WizardState result{};
        for (unsigned i = 0; i < result.words.size(); ++i)
            result.words[i] = read<Word>(wizard.data(), 0x200 + 4 * i);
        result.word_50 = read<Word>(wizard.data(), 0x50);
        result.motion_track = read<Word>(wizard.data(), 0x1f0);
        result.enabled = read<BYTE>(wizard.data(), 0x1f5);
        result.gate = read<BYTE>(wizard.data(), 0x1f6);
        result.mirror = read<BYTE>(wizard.data(), 0x1f7);
        result.behavior = read<Word>(wizard.data(), 0x1fc);
        return result;
    }
    void record(Word type, Word row, Word value) {
        const Word index = output->count++;
        if (index >= output->events.size()) { overflow = true; return; }
        output->events[index] = {type, row, value, state()};
    }
};
WizardRun* wizard_run;
using Count = Word (__thiscall*)(void*);
using Category = Word (__fastcall*)(void*, Word);
Count original_count;
Category original_category;
Word __fastcall count_callback(void* control, void*) {
    const Word count = original_count(control);
    wizard_run->record(3, 0, count);
    return count;
}
Word __fastcall category_callback(void* control, Word row) {
    if (row >= wizard_run->input->count) { wizard_run->overflow = true; return 0; }
    const Word category = wizard_run->input->source
        ? original_category(control, row) : wizard_run->input->categories[row];
    wizard_run->record(4, row, category);
    return category;
}
void __stdcall provider_callback(void*, Word row, Word flags) { wizard_run->record(1, row, flags); }
void __stdcall manual_callback(void*, Word row, Word flags) { wizard_run->record(2, row, flags); }
void __fastcall reset_callback(void*, void*) { wizard_run->record(5, 0, 0); }

bool run_wizard(const BYTE* wizard, const BYTE* control, const WizardRequest& input, WizardReply& output) {
    if (input.count > max_rows || input.steps == 0 || input.steps > max_steps || input.source > 1 ||
        input.state.enabled > 255 || input.state.gate > 255 || input.state.mirror > 255) return false;
    for (unsigned i = 0; i < input.count; ++i) if (input.tags[i] > 40) return false;
    const auto* control_table = control + 0x3d1b4;
    if (read<const BYTE*>(control_table, 0x0c) != control + 0x8830 ||
        read<const BYTE*>(control_table, 0x24) != control + 0x2c3a0) return false;
    original_count = reinterpret_cast<Count>(const_cast<BYTE*>(control) + 0x8830);
    original_category = reinterpret_cast<Category>(const_cast<BYTE*>(control) + 0x2c3a0);
    std::array<const void*, 10> control_methods{};
    control_methods[0x0c / 4] = reinterpret_cast<const void*>(count_callback);
    control_methods[0x24 / 4] = reinterpret_cast<const void*>(category_callback);
    std::array<BYTE, 0x5bc> control_object{};
    std::array<std::array<BYTE, 0x4c>, max_rows> rows{};
    std::array<BYTE*, max_rows> row_table{};
    for (unsigned i = 0; i < max_rows; ++i) {
        row_table[i] = rows[i].data();
        write(rows[i].data(), 0x48, &input.tags[i]);
    }
    write(control_object.data(), 0, control_methods.data());
    write(control_object.data(), 0x5b0, row_table.data());
    write(control_object.data(), 0x5b4, input.count);
    std::array<const void*, 11> provider_methods{};
    std::array<const void*, 6> manual_methods{};
    std::array<const void*, 2> motion_methods{};
    provider_methods[0x28 / 4] = reinterpret_cast<const void*>(provider_callback);
    manual_methods[0x14 / 4] = reinterpret_cast<const void*>(manual_callback);
    motion_methods[1] = reinterpret_cast<const void*>(reset_callback);
    const void* provider = provider_methods.data();
    const void* manual = manual_methods.data();
    WizardRun run{&input};
    write(run.wizard.data(), 0x60, control_object.data());
    write(run.wizard.data(), 0x64, input.manual ? &manual : nullptr);
    write(run.wizard.data(), 0x68, input.provider ? &provider : nullptr);
    write(run.wizard.data(), 0x6c, motion_methods.data());
    for (unsigned i = 0; i < input.state.words.size(); ++i)
        write(run.wizard.data(), 0x200 + i * 4, input.state.words[i]);
    write(run.wizard.data(), 0x50, input.state.word_50);
    write(run.wizard.data(), 0x1f0, input.state.motion_track);
    write(run.wizard.data(), 0x1f5, static_cast<BYTE>(input.state.enabled));
    write(run.wizard.data(), 0x1f6, static_cast<BYTE>(input.state.gate));
    write(run.wizard.data(), 0x1f7, static_cast<BYTE>(input.state.mirror));
    write(run.wizard.data(), 0x1fc, input.state.behavior);
    using Set = void (__stdcall*)(void*, Word, Word);
    using Publish = void (__thiscall*)(void*);
    wizard_run = &run;
    for (unsigned i = 0; i < input.steps; ++i) {
        run.output = &output[i];
        const auto step = input.step[i];
        if (step.entry == 0)
            reinterpret_cast<Set>(const_cast<BYTE*>(wizard) + 0x2070)(run.wizard.data(), step.mask, step.policy);
        else if (step.entry == 1)
            reinterpret_cast<Publish>(const_cast<BYTE*>(wizard) + 0x3890)(run.wizard.data());
        else { wizard_run = nullptr; return false; }
        output[i].state = run.state();
    }
    wizard_run = nullptr;
    return !run.overflow;
}

template<typename Request, typename Reply, typename Run>
int batch(Run run) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    for (;;) {
        Request request{};
        const auto size = std::fread(&request, 1, sizeof(request), stdin);
        if (!size && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 3;
        if (size != sizeof(request)) return 4;
        Reply reply{};
        if (!run(request, reply)) return 5;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 3;
    }
}
} // namespace

namespace world_flags_batch {

using Word = std::uint32_t;
using GetFlags = Word (__stdcall*)(void*, Word);
using SetFlags = void (__stdcall*)(void*, Word, Word);
using Manager = std::array<BYTE, 0x170>;

constexpr unsigned max_rows = 8;
constexpr unsigned max_events = 64;
constexpr Word sentinel = 0xffff'ffff;

struct Request {
    Word operation, row, flags, row_count;
    std::array<Word, max_rows> tags;
    Word has_metadata, metadata_flags, has_identity, scene_kind, setter_reply;
    Manager manager;
};

struct Event {
    std::array<Word, 4> args;
    Word kind, result, row_state, pose0, pose1, pose_bytes, pose_reference, device_pending;
};

struct Reply {
    Word result, event_count;
    Manager manager;
    std::array<Event, max_events> events;
};

static_assert(sizeof(Request) == 436);
static_assert(sizeof(Event) == 48);
static_assert(sizeof(Reply) == 3448);

struct Fixture {
    const Request& request;
    Reply& reply;
    Manager manager;
    std::array<BYTE, 0x64> metadata{};
    const void* identity{};
    bool overflow{};

    void record(Word kind, std::array<Word, 4> args, Word result = 0) {
        if (reply.event_count == max_events) {
            overflow = true;
            return;
        }
        const Word row = request.row == sentinel ? 0x45 : request.row;
        reply.events[reply.event_count++] = {
            args, kind, result, read<Word>(manager.data(), 0x58 + 4 * row),
            read<Word>(manager.data(), 0x20), read<Word>(manager.data(), 0x24),
            read<std::uint16_t>(manager.data(), 0x28), read<Word>(manager.data(), 0x2c),
            read<BYTE>(manager.data(), 0x3c),
        };
    }
};

Fixture* current;

Word read_pose(Word slot, Word* value) {
    current->record(1, {slot, value[0], value[1], value[2]});
    value[0] = 0x3f80'0000;
    value[1] = 0x4000'0000;
    value[2] = 0x4040'0000;
    return 0;
}

Word __stdcall read_pose_0c(const void*, Word* value) { return read_pose(0x0c, value); }
Word __stdcall read_pose_10(const void*, Word* value) { return read_pose(0x10, value); }

Word __stdcall read_tag(const void*, Word row) {
    const Word tag = current->request.tags[row];
    current->record(2, {row, 0, 0, 0}, tag);
    return tag;
}

Word __stdcall read_metadata(const void*, Word row, Word selector, const void** out) {
    const bool available = current->request.has_metadata != 0;
    if (available) *out = current->metadata.data();
    current->record(3, {row, selector, available ? current->request.metadata_flags : 0, 0}, Word(available));
    return Word(available);
}

Word __stdcall find(const void*, Word start, Word tag) {
    Word row = sentinel;
    for (Word index = start; index < current->request.row_count; ++index) {
        if (current->request.tags[index] == tag) {
            row = index;
            break;
        }
    }
    current->record(4, {start, tag, 0, 0}, row);
    return row;
}

Word __fastcall query_owner(void*, Word iid, const void** out) {
    *out = current->request.has_identity ? &current->identity : nullptr;
    const auto status = Word(*out != nullptr);
    current->record(5, {iid, 0, 0, 0}, status);
    return status;
}

Word __stdcall read_kind(const void*) {
    const Word kind = current->request.scene_kind;
    current->record(6, {}, kind);
    return kind;
}

Word __stdcall set_mode(const void*, Word row, Word mode) {
    const Word result = current->request.setter_reply;
    current->record(7, {row, mode, 0, 0}, result);
    return result;
}

Word __stdcall write_pose(const void*, Word row, const Word* value) {
    current->record(8, {row, value[0], value[1], value[2]});
    return 0;
}

bool execute(const BYTE* dll, const Request& request, Reply& reply) {
    const Word row = request.row == sentinel ? 0x45 : request.row;
    if (request.operation > 1 || request.row_count > max_rows || row >= 0x46 ||
        (request.operation == 1 && row != 0x45 && row >= request.row_count)) return false;

    Fixture fixture{request, reply, request.manager};
    current = &fixture;
    std::array<const void*, 1> manager_methods{reinterpret_cast<const void*>(query_owner)};
    std::array<const void*, 15> control_methods{};
    std::array<const void*, 5> actor_methods{};
    std::array<const void*, 15> identity_methods{};
    control_methods[0x0c / 4] = reinterpret_cast<const void*>(read_metadata);
    control_methods[0x18 / 4] = reinterpret_cast<const void*>(set_mode);
    control_methods[0x1c / 4] = reinterpret_cast<const void*>(read_tag);
    control_methods[0x24 / 4] = reinterpret_cast<const void*>(find);
    control_methods[0x38 / 4] = reinterpret_cast<const void*>(write_pose);
    actor_methods[0x0c / 4] = reinterpret_cast<const void*>(read_pose_0c);
    actor_methods[0x10 / 4] = reinterpret_cast<const void*>(read_pose_10);
    identity_methods[0x38 / 4] = reinterpret_cast<const void*>(read_kind);
    const void* control = control_methods.data();
    const void* actor = actor_methods.data();
    fixture.identity = identity_methods.data();
    write(fixture.metadata.data(), 0x60, request.metadata_flags);
    const std::array<unsigned, 3> offsets{0, 0x0c, 0x10};
    const std::array<const void*, 3> pointers{manager_methods.data(), &control, &actor};
    for (unsigned index = 0; index < offsets.size(); ++index)
        write(fixture.manager.data(), offsets[index], pointers[index]);

    if (request.operation == 0) {
        const auto read_flags = reinterpret_cast<GetFlags>(dll + 0xf000);
        reply.result = read_flags(fixture.manager.data(), request.row);
    } else {
        const auto set_flags = reinterpret_cast<SetFlags>(dll + 0xed20);
        set_flags(fixture.manager.data(), request.row, request.flags);
    }
    current = nullptr;
    if (fixture.overflow) return false;
    for (unsigned index = 0; index < offsets.size(); ++index) {
        if (read<const void*>(fixture.manager.data(), offsets[index]) != pointers[index]) return false;
        write(fixture.manager.data(), offsets[index], read<Word>(request.manager.data(), offsets[index]));
    }
    reply.manager = fixture.manager;
    return true;
}

} // namespace world_flags_batch

int wmain(int argc, wchar_t** argv) {
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    if (argc == 3 && std::wcscmp(argv[1], L"--owner") == 0) {
        const auto iron = map_gog_image(argv[2], 1175552, {
            0xd1,0xdc,0x4e,0xa8,0x53,0x5e,0x20,0x69,0xb0,0xa0,0x5c,0x9e,0x8b,0xe2,0x72,0x4d,
            0xd4,0x38,0xba,0x44,0xcc,0xa7,0xa8,0x30,0x07,0xd8,0xb2,0xe5,0x0f,0x9e,0x35,0xfa});
        if (!iron) return 2;
        return batch<OwnerRequest, OwnerReply>([&](const auto& in, auto& out) {
            return run_owner(reinterpret_cast<const BYTE*>(iron), in, out);
        });
    }
    if (argc == 4 && std::wcscmp(argv[1], L"--wizard") == 0) {
        const auto wizard = map_gog_image(argv[2], 77824, {
            0x99,0x16,0xde,0x6f,0xb6,0xc0,0x6d,0xbc,0x0b,0x2b,0x97,0xf8,0x1c,0x65,0x8e,0x64,
            0x61,0x8a,0x89,0xa6,0x13,0xb8,0xcf,0x08,0x19,0xbe,0x57,0x92,0xea,0x8b,0x0e,0x13});
        const auto control = map_gog_image(argv[3], 299008, {
            0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
            0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
        if (!wizard || !control) return 2;
        return batch<WizardRequest, WizardReply>([&](const auto& in, auto& out) {
            return run_wizard(reinterpret_cast<const BYTE*>(wizard), reinterpret_cast<const BYTE*>(control), in, out);
        });
    }
    if (argc == 3 && std::wcscmp(argv[1], L"--world") == 0) {
        const auto world = map_gog_image(argv[2], 208896, {
            0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
            0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e});
        if (!world) return 2;
        return batch<world_flags_batch::Request, world_flags_batch::Reply>([&](const auto& in, auto& out) {
            return world_flags_batch::execute(reinterpret_cast<const BYTE*>(world), in, out);
        });
    }
    return 1;
}
