// Build with x86 MSVC /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Four dependent calls per binary request, using the SHA-checked Control.dll.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr unsigned steps = 4, events = 3, event_words = 10;
struct StepInput {
    Word hit, query_status, query_write, lookup_change, lookup_pair[2];
    Word query_change, query_pair[2], write_mask, values[3], callback_status;
    Word pair_write_mask, pair_values[2], transform_status, matrix[16];
};
struct Request { Word pair[2], output[3], seeded, seed; StepInput step[steps]; };
struct StepOutput {
    Word scene, pair[2], output[3], event_count, event[events][event_words];
    Word fpu[22]; // CW/SW, full tag word, and eight 80-bit logical registers.
};
struct Response { StepOutput step[steps]; };
static_assert(sizeof(void*) == 4 && sizeof(StepInput) == 34 * 4);
static_assert(sizeof(Request) == (7 + steps * 34) * 4);
static_assert(sizeof(StepOutput) == (7 + events * event_words + 22) * 4);

struct Fixture {
    const BYTE* dll;
    const StepInput* input;
    StepOutput* result;
    Word* weapon;
    Word* scene;
    Word* iface;
    Word* map;
    bool valid;
};
static Fixture* active;

static Word* event(Word kind, Word receiver, Word arg, Word extra, Word identity) {
    auto& count = active->result->event_count;
    if (count >= events) { active->valid = false; return active->result->event[0]; }
    Word* record = active->result->event[count++];
    record[0] = kind; record[1] = receiver; record[2] = arg;
    record[3] = extra; record[4] = identity;
    return record;
}

static void change_pair(Word enabled, const Word* value) {
    if (enabled) { active->weapon[0x108 / 4] = value[0]; active->weapon[0x10c / 4] = value[1]; }
}

// The map slot uses stdcall, including the explicit receiver argument.
static Word* __stdcall lookup(Word* map, Word id) {
    if (map != active->map) active->valid = false;
    event(1, 1, id, 0, 0);
    change_pair(active->input->lookup_change, active->input->lookup_pair);
    return active->input->hit ? active->scene : nullptr;
}

// The query slot takes the selector in EDX and the output pointer on stack.
static Word __fastcall query(Word* scene, Word selector, Word** output) {
    if (scene != active->scene) active->valid = false;
    Word* record = event(2, 2, selector, *output == nullptr ? 0 : 1, 0);
    (void)record;
    if (active->input->query_write) *output = active->iface;
    change_pair(active->input->query_change, active->input->query_pair);
    return active->input->query_status;
}

// The queried interface receives the pair in EDX and three stack arguments.
static Word __fastcall target(Word* iface, Word* pair, Word selector, Word* output, const BYTE* context) {
    if (iface != active->iface) active->valid = false;
    const auto rva = static_cast<Word>(context - active->dll);
    if (rva != 0x48238 && rva != 0x48348) active->valid = false;
    const Word identity = pair == active->weapon + 0x108 / 4 ? 1u : 0u;
    Word* record = event(3, 3, selector, rva, identity);
    record[5] = pair[0]; record[6] = pair[1];
    record[7] = output[0]; record[8] = output[1]; record[9] = output[2];
    const auto& input = *active->input;
    for (unsigned i = 0; i < 2; ++i) if (input.pair_write_mask & (1u << i)) pair[i] = input.pair_values[i];
    for (unsigned i = 0; i < 3; ++i) if (input.write_mask & (1u << i)) output[i] = input.values[i];
    return input.callback_status;
}

static Word __stdcall transform(Word* scene, Word selector, const Word** matrix) {
    if (scene != active->scene) active->valid = false;
    event(4, 2, selector, 0, 0);
    *matrix = active->input->matrix;
    return active->input->transform_status;
}

static void initialize_fpu(Word seeded, Word seed) {
    const std::uint16_t cw = 0x007f;
    __asm {
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw cw
    }
    if (seeded) { __asm fld dword ptr [seed] }
}

static void unpack(const BYTE* image, Word* result) {
    std::uint16_t cw, sw, tags;
    std::memcpy(&cw, image, 2);
    std::memcpy(&sw, image + 4, 2);
    std::memcpy(&tags, image + 8, 2);
    result[0] = Word(sw) | (Word(cw) << 16);
    result[1] = tags;
    std::memcpy(result + 2, image + 28, 80);
}

static int fault_filter(EXCEPTION_POINTERS* exception, const BYTE* dll, Word* fault) {
    const auto* address = static_cast<const BYTE*>(exception->ExceptionRecord->ExceptionAddress);
    if (exception->ExceptionRecord->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || address < dll ||
        address >= dll + 299008) return EXCEPTION_CONTINUE_SEARCH;
    *fault = static_cast<Word>(address - dll);
    return EXCEPTION_EXECUTE_HANDLER;
}

// A successful query with a null output dereferences null at one of two
// instructions. Observe that fault without passing malformed objects to a slot.
__declspec(noinline) static Word guarded_call(const BYTE* entry, Word* self, Word* output_ptr, const BYTE* dll) {
    Word fault = 0;
    __try {
        __asm {
            mov ecx, self
            push output_ptr
            call entry
        }
    } __except (fault_filter(GetExceptionInformation(), dll, &fault)) {
        return fault;
    }
    return 0;
}

static bool run(const BYTE* dll, const Request& input, Response& result, Word expected_fault = 0) {
    if (input.seeded > 1) return false;
    std::array<Word, 0x110 / 4> weapon;
    std::array<Word, 0x44 / 4> owner;
    std::array<Word, 1> map, scene, iface;
    std::array<Word, 12> map_vtable{};
    std::array<Word, 9> scene_vtable{};
    std::array<Word, 4> iface_vtable{};
    weapon.fill(0x4192c357); owner.fill(0xf14e3698);
    map_vtable[0x2c / 4] = reinterpret_cast<Word>(lookup);
    scene_vtable[0] = reinterpret_cast<Word>(query);
    scene_vtable[0x20 / 4] = reinterpret_cast<Word>(transform);
    iface_vtable[0x0c / 4] = reinterpret_cast<Word>(target);
    map[0] = reinterpret_cast<Word>(map_vtable.data());
    scene[0] = reinterpret_cast<Word>(scene_vtable.data());
    iface[0] = reinterpret_cast<Word>(iface_vtable.data());
    weapon[0x3c / 4] = reinterpret_cast<Word>(owner.data());
    owner[0x40 / 4] = reinterpret_cast<Word>(map.data());
    weapon[0x108 / 4] = input.pair[0]; weapon[0x10c / 4] = input.pair[1];
    std::array<Word, 3> output{input.output[0], input.output[1], input.output[2]};
    auto expected_weapon = weapon;
    const auto expected_owner = owner;
    const auto expected_map = map, expected_scene = scene, expected_iface = iface;
    const auto expected_map_vtable = map_vtable;
    const auto expected_scene_vtable = scene_vtable;
    const auto expected_iface_vtable = iface_vtable;
    Fixture fixture{dll, nullptr, nullptr, weapon.data(), scene.data(), iface.data(), map.data(), true};
    active = &fixture;
    const BYTE* entry = dll + 0x2a8c0;
    Word* self = weapon.data();
    Word* output_ptr = output.data();
    alignas(16) BYTE saved[512], state[108];
    __asm fxsave saved
    initialize_fpu(input.seeded, input.seed);
    if (expected_fault) {
        fixture.input = &input.step[0];
        fixture.result = &result.step[0];
        const Word fault = guarded_call(entry, self, output_ptr, dll);
        __asm fxrstor saved
        active = nullptr;
        return fixture.valid && fault == expected_fault && result.step[0].event_count == 2 &&
            output[0] == input.output[0] && output[1] == input.output[1] && output[2] == input.output[2];
    }
    for (unsigned i = 0; i < steps; ++i) {
        auto& step = result.step[i];
        fixture.input = &input.step[i]; fixture.result = &step;
        Word returned;
        __asm {
            mov ecx, self
            push output_ptr
            call entry
            mov returned, eax
            fnsave state
            frstor state
        }
        if (returned != 0 && returned != reinterpret_cast<Word>(scene.data())) fixture.valid = false;
        step.scene = returned ? 1 : 0;
        step.pair[0] = weapon[0x108 / 4]; step.pair[1] = weapon[0x10c / 4];
        for (unsigned j = 0; j < 3; ++j) step.output[j] = output[j];
        unpack(state, step.fpu);
        expected_weapon[0x108 / 4] = step.pair[0]; expected_weapon[0x10c / 4] = step.pair[1];
        if (weapon != expected_weapon || owner != expected_owner || map != expected_map ||
            scene != expected_scene || iface != expected_iface || map_vtable != expected_map_vtable ||
            scene_vtable != expected_scene_vtable || iface_vtable != expected_iface_vtable ||
            (step.fpu[0] >> 16) != 0x007f) fixture.valid = false;
    }
    __asm fxrstor saved
    active = nullptr;
    return fixture.valid;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 2 && argc != 3) || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = map_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    });
    if (!module) return 3;
    if (argc == 3) {
        if (std::wcscmp(argv[2], L"--null-interface") != 0) return 2;
        Request input{};
        input.step[0].hit = 1;
        input.step[0].query_status = 1;
        Response world{}, temporary{};
        input.pair[0] = 7; input.pair[1] = 8;
        const bool world_ok = run(reinterpret_cast<BYTE*>(module), input, world, 0x2a953);
        input.pair[0] = 0;
        const bool temporary_ok = run(reinterpret_cast<BYTE*>(module), input, temporary, 0x2a976);
        std::printf("QI success/null world=%u temporary=%u\n", unsigned{world_ok}, unsigned{temporary_ok});
        return world_ok && temporary_ok ? 0 : 7;
    }
    for (;;) {
        Request input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) break;
        Response output{};
        if (size != sizeof(input) || !run(reinterpret_cast<BYTE*>(module), input, output)) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    return std::fflush(stdout) ? 6 : 0;
}
