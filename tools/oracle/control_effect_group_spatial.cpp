// 32-bit Control.dll +2800 type 5 spatial effect fixture.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Input {
    Word row[25]; BYTE conditions[16];
    Word tail, serial, group, group_value, manager, source, position[4], scene, mode, mxcsr;
};
struct Event { Word words[19]; };
struct Output {
    Event events[8]; Word count, serial; BYTE conditions[16];
    Word status, tags; BYTE st[8][10]; Word mxcsr, unchanged;
};
static_assert(sizeof(Input) == 168 && sizeof(Output) == 728, "wire format");
struct Object { const void** vtable; };
static void* entry;
static const Input* request;
static Output* result;
static void* manager_object;
static void* source_object;
static void* scene_object;
static Word scene_counter;
static bool valid;
alignas(16) static BYTE host_fp[512], initial_fp[108], final_fp[108];
static Word initial_csr, final_csr;
static void put16(BYTE* p, unsigned v) { p[0] = static_cast<BYTE>(v); p[1] = static_cast<BYTE>(v >> 8); }
static Word get16(const BYTE* p) { return p[0] | (Word(p[1]) << 8); }
static void record(Word kind, const Word* words, unsigned count) {
    if (result->count >= 8 || count > 18) { valid = false; return; }
    auto& event = result->events[result->count++];
    event.words[0] = kind;
    std::memcpy(event.words + 1, words, count * sizeof(Word));
}
static Word __stdcall find_effect(void* self, const Word* archive, const Word* name) {
    if (self != manager_object || !archive || name != archive + 8) { valid = false; return 0; }
    record(1, archive, 16);
    return 99;
}
static void __fastcall source_position(void* self, Word mode, Word* output) {
    if (self != source_object || mode != 2 || output[0] || output[1] || output[2] || output[3]) {
        valid = false; return;
    }
    record(2, &mode, 1);
    std::memcpy(output, request->position, 16);
}
static Word __fastcall scene_clock(void* self, void*) {
    if (self != scene_object) valid = false;
    const Word value = ++scene_counter;
    record(3, &value, 1);
    return value;
}
static void __stdcall create_effect(void* self, Word resource, const Word* context, Word id) {
    if (self != manager_object) valid = false;
    const Word values[] = {resource, context[0], context[1], id};
    record(4, values, 4);
}
static void __stdcall set_matrix(void* self, Word id, Word mode, const Word* matrix) {
    if (self != manager_object) valid = false;
    Word values[18] = {id, mode};
    std::memcpy(values + 2, matrix, 64);
    record(5, values, 18);
}

static bool invoke(const Input& in, Output& out) {
    if (in.row[3] != 5 || in.mode > 2 || ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80)) return false;
    std::memset(&out, 0, sizeof(out));
    const void* manager_vtable[11]{};
    const void* source_vtable[13]{};
    const void* scene_vtable[10]{};
    manager_vtable[4] = reinterpret_cast<void*>(find_effect);
    manager_vtable[5] = reinterpret_cast<void*>(create_effect);
    manager_vtable[10] = reinterpret_cast<void*>(set_matrix);
    source_vtable[12] = reinterpret_cast<void*>(source_position);
    scene_vtable[9] = reinterpret_cast<void*>(scene_clock);
    Object manager{manager_vtable}, source{source_vtable}, scene{scene_vtable};
    manager_object = &manager; source_object = &source; scene_object = &scene;
    Word group_data[26] = {1};
    std::memcpy(group_data + 1, in.row, 100);
    const Word* groups[] = {group_data};
    const Word values[] = {in.group_value};
    std::array<Word, 0x620 / 4> owner;
    std::memset(owner.data(), 0xa5, sizeof(owner));
    owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    owner[0x38 / 4] = in.source ? reinterpret_cast<Word>(&source) : 0;
    owner[0x3c / 4] = in.manager ? reinterpret_cast<Word>(&manager) : 0;
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(values);
    owner[0x5e4 / 4] = in.serial;
    std::memcpy(owner.data() + 0x378 / 4, in.conditions, 16);
    reinterpret_cast<BYTE*>(owner.data())[0x618] = static_cast<BYTE>(in.tail);
    const auto before = owner;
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
    initial_csr = in.mxcsr;
    result = &out; request = &in; scene_counter = in.scene; valid = true;
    Word* address = owner.data();
    const Word group = in.group;
    __asm {
        fxsave host_fp
        frstor initial_fp
        ldmxcsr initial_csr
        mov ecx, address
        push group
        call dword ptr [entry]
        fnsave final_fp
        stmxcsr final_csr
        fxrstor host_fp
    }
    out.serial = owner[0x5e4 / 4];
    std::memcpy(out.conditions, owner.data() + 0x378 / 4, 16);
    out.status = get16(final_fp + 4); out.tags = get16(final_fp + 8);
    std::memcpy(out.st, final_fp + 28, sizeof(out.st));
    out.mxcsr = final_csr;
    const auto* a = reinterpret_cast<const BYTE*>(owner.data());
    const auto* b = reinterpret_cast<const BYTE*>(before.data());
    out.unchanged = 1;
    for (unsigned i = 0; i < sizeof(owner); ++i)
        if (a[i] != b[i] && i != 0x387) out.unchanged = 0;
    return valid;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    if (!control) return 2;
    reinterpret_cast<void (__cdecl*)()>(control + 0x3d70)();
    const Word expected[] = {0,0x3f800000,0,0, 0,0,0x3f800000,0, 0x3f800000,0,0,0, 0,0,0,0x3f800000};
    if (std::memcmp(control + 0x41ba8, expected, sizeof(expected)) ||
        *reinterpret_cast<Word*>(control + 0x3b238) != 0x3a83126f) return 7;
    entry = control + 0x2800;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        Input input;
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input)) return 4;
        Output output;
        if (!invoke(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 6 : 0;
}
