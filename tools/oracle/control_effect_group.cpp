// Standalone 32-bit Control.dll RVA 0x22c0 and 0x2800 fixtures.
// --stdio compares the condition EAX. --group compares calls, state and x87.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <cstdint>
#include <array>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <filesystem>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Input { BYTE conditions[16]; Word row[25]; };
static_assert(sizeof(Input) == 116, "wire format");
static void* entry;

struct GroupInput {
    Word row[25];
    BYTE conditions[16];
    Word tail, serial, group, clock_index, scene, position[4], scale[3];
    Word points[3][9], keys[3], nodes[3], manager, mxcsr, mode, group_value;
};
struct Event { Word words[19]; };
struct GroupOutput {
    Event events[8];
    Word count, serial;
    BYTE conditions[16];
    Word status, tags;
    BYTE st[8][10];
    Word mxcsr, cell;
};
static_assert(sizeof(GroupInput) == 312 && sizeof(GroupOutput) == 728, "group wire format");
struct PointLink { const Word* point; Word key, node; };
struct Object { const void** vtable; };
static GroupOutput* output;
static const GroupInput* request;
static Word scene_counter;
static bool valid;
static void* group_entry;
static const Word* scene_reference;
alignas(16) static BYTE host_fp[512], initial_fp[108], final_fp[108];
static Word initial_csr, final_csr;
static void put16(BYTE* p, unsigned value) {
    p[0] = static_cast<BYTE>(value);
    p[1] = static_cast<BYTE>(value >> 8);
}
static Word get16(const BYTE* p) { return p[0] | (Word(p[1]) << 8); }
static void record(Word kind, const Word* words, unsigned count) {
    if (output->count >= 8 || count > 18) { valid = false; return; }
    auto& event = output->events[output->count++];
    event.words[0] = kind;
    std::memcpy(event.words + 1, words, count * sizeof(Word));
}
static Word __stdcall find_effect(void*, const Word* archive, const Word* name) {
    valid &= archive != nullptr && name == archive + 8;
    record(1, archive, 16);
    return 99;
}
static Word __stdcall clock_index(void*, Word group) {
    record(2, &group, 1);
    return request->clock_index;
}
static Word __fastcall scene_clock(void*, void*) {
    const Word value = ++scene_counter;
    record(3, &value, 1);
    return value;
}
static void __stdcall create_effect(void*, Word resource, const Word* context, Word selector) {
    const Word values[] = {resource, context[0], context[1], selector};
    record(4, values, 4);
}
static void __fastcall scene_position(void*, const Word* context, Word mode, Word* out, const Word* zero) {
    if (mode != 1 || zero != scene_reference ||
        out[0] || out[1] || out[2] || out[3]) {
        std::fprintf(stderr, "scene_position: mode %u zero %x %x %x %x out %x %x %x %x\n",
            mode, zero[0], zero[1], zero[2], zero[3], out[0], out[1], out[2], out[3]);
        valid = false;
    }
    const Word args[] = {context[0], context[1], zero[0], zero[1], zero[2], zero[3]};
    record(5, args, 6);
    std::memcpy(out, request->position, 16);
}
static void __stdcall set_position(void*, Word selector, const Word* position) {
    const Word values[] = {selector, position[0], position[1], position[2]};
    record(6, values, 4);
}
static void __stdcall set_transform(void*, Word selector, Word mode, const Word* transform) {
    const Word values[] = {selector, mode, transform[0], transform[1], transform[2], transform[3]};
    record(7, values, 6);
}
static void __stdcall set_matrix(void*, Word selector, Word mode, const Word* matrix) {
    Word values[18] = {selector, mode};
    std::memcpy(values + 2, matrix, 64);
    record(8, values, 18);
}

static bool invoke_group(const GroupInput& in, GroupOutput& out, Word* cell) {
    if (in.mode > 2 || ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80)) return false;
    if (in.row[3] != 3 && in.row[3] != 4) return false;
    if (in.row[3] == 4 && (in.row[4] >= 32 || in.row[5] >= 32 || in.row[6] >= 32)) return false;
    std::memset(&out, 0, sizeof(out));
    const void* effect_vtable[11]{};
    const void* clock_vtable[15]{};
    const void* scene_vtable[10]{};
    const void* position_vtable[4]{};
    effect_vtable[4] = reinterpret_cast<void*>(find_effect);
    effect_vtable[5] = reinterpret_cast<void*>(create_effect);
    effect_vtable[8] = reinterpret_cast<void*>(set_position);
    effect_vtable[9] = reinterpret_cast<void*>(set_transform);
    effect_vtable[10] = reinterpret_cast<void*>(set_matrix);
    clock_vtable[14] = reinterpret_cast<void*>(clock_index);
    scene_vtable[9] = reinterpret_cast<void*>(scene_clock);
    position_vtable[3] = reinterpret_cast<void*>(scene_position);
    Object effect{effect_vtable}, clock{clock_vtable}, scene{scene_vtable}, position{position_vtable};
    Word group[26] = {1};
    std::memcpy(group + 1, in.row, 100);
    const Word* groups[] = {group};
    const Word times[] = {in.group_value};
    PointLink links[32];
    for (unsigned i = 0; i < 32; ++i) {
        const unsigned source = i % 3;
        links[i] = {in.points[source], i < 3 ? in.keys[i] : 0x80000000u + i, in.nodes[source]};
    }
    std::array<Word, 0x620 / 4> owner{};
    owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    owner[0x20 / 4] = reinterpret_cast<Word>(&clock);
    owner[0x28 / 4] = reinterpret_cast<Word>(&position);
    owner[0x3c / 4] = in.manager ? reinterpret_cast<Word>(&effect) : 0;
    owner[0x58 / 4] = reinterpret_cast<Word>(links);
    owner[0x5c / 4] = 32;
    std::memcpy(reinterpret_cast<BYTE*>(owner.data()) + 0x378, in.conditions, 16);
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(times);
    std::memcpy(owner.data() + 0x53c / 4, in.scale, 12);
    owner[0x5e4 / 4] = in.serial;
    reinterpret_cast<BYTE*>(owner.data())[0x618] = static_cast<BYTE>(in.tail);
    std::memset(initial_fp, 0, sizeof(initial_fp));
    put16(initial_fp, 0x007f);
    put16(initial_fp + 4, in.mode == 0 ? 0 : in.mode == 1 ? 0x3800 : 0x3020);
    put16(initial_fp + 8, in.mode == 0 ? 0xffff : in.mode == 1 ? 0x3fff : 0x0fff);
    const BYTE one_half[10] = {0,0,0,0,0,0,0,0xc0,0xff,0x3f};
    const BYTE negative[10] = {0,0,0,0,0,0,0,0x90,0x00,0xc0};
    if (in.mode == 1) std::memcpy(initial_fp + 28, one_half, 10);
    if (in.mode == 2) {
        std::memcpy(initial_fp + 28, negative, 10);
        std::memcpy(initial_fp + 38, one_half, 10);
    }
    *cell = 0;
    initial_csr = in.mxcsr;
    output = &out;
    request = &in;
    scene_counter = in.scene;
    valid = true;
    Word* address = owner.data();
    const Word group_id = in.group;
    __asm {
        fxsave host_fp
        frstor initial_fp
        ldmxcsr initial_csr
        mov ecx, address
        push group_id
        call dword ptr [group_entry]
        fnsave final_fp
        stmxcsr final_csr
        fxrstor host_fp
    }
    out.serial = owner[0x5e4 / 4];
    std::memcpy(out.conditions, reinterpret_cast<BYTE*>(owner.data()) + 0x378, 16);
    out.status = get16(final_fp + 4);
    out.tags = get16(final_fp + 8);
    std::memcpy(out.st, final_fp + 28, sizeof(out.st));
    out.mxcsr = final_csr;
    out.cell = *cell;
    if (!valid) std::fprintf(stderr, "group trace failed, count %u\n", out.count);
    return valid;
}

static Word invoke(Input& input) {
    const Input before = input;
    const BYTE* conditions = input.conditions;
    const Word* row = input.row;
    Word result;
    __asm {
        mov ecx, conditions
        push row
        call dword ptr [entry]
        mov result, eax
    }
    if (std::memcmp(&input, &before, sizeof(input))) std::abort();
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const bool group_mode = !std::wcscmp(argv[2], L"--group");
    if (!group_mode && std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    if (!control) return 2;
    entry = control + 0x22c0;
    group_entry = control + 0x2800;
    scene_reference = reinterpret_cast<const Word*>(control + 0x41db0);
    Word* cell = nullptr;
    if (group_mode) {
        auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
        auto word = [control](unsigned offset) { return *reinterpret_cast<Word*>(control + offset); };
        const auto* fast = reinterpret_cast<const Word*>(word(0x3b0a8));
        HMODULE fast_image = nullptr;
        if (!ngi || !fast || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
            GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, reinterpret_cast<LPCWSTR>(fast), &fast_image) ||
            reinterpret_cast<BYTE*>(fast_image) != ngi ||
            fast[0x34 / 4] != reinterpret_cast<Word>(ngi + 0x1d7b0) ||
            fast[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50)) return 7;
        if (word(0x41d80) != 0x3f800000 || word(0x41d84) || word(0x41d88))
            reinterpret_cast<void (__cdecl*)()>(control + 0x3e40)();
        if (word(0x41d90) || word(0x41d94) != 0x3f800000 || word(0x41d98))
            reinterpret_cast<void (__cdecl*)()>(control + 0x3e60)();
        if (word(0x41cd0) != 0x3f800000 || word(0x41d0c) != 0x3f800000)
            reinterpret_cast<void (__cdecl*)()>(control + 0x3cc0)();
        cell = reinterpret_cast<Word*>(ngi + 0x3722c);
    }
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        if (group_mode) {
            GroupInput input;
            const auto n = std::fread(&input, 1, sizeof(input), stdin);
            if (!n && std::feof(stdin)) break;
            if (n != sizeof(input)) return 4;
            GroupOutput result;
            if (!invoke_group(input, result, cell) ||
                std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 5;
            continue;
        }
        Input input;
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input)) return 4;
        const Word result = invoke(input);
        if (std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 5;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 6 : 0;
}
