// 32-bit Control.dll +2800 type 14 oracle.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <filesystem>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Input {
    Word row[25]; BYTE conditions[16];
    Word tail, serial, group, group_value, manager, clock_index, scene, mode, mxcsr;
};
struct Event { Word words[19]; };
struct Output {
    Event events[8]; Word count, serial; BYTE conditions[16];
    Word status, tags; BYTE st[8][10]; Word mxcsr, unchanged;
};
static_assert(sizeof(Input) == 152 && sizeof(Output) == 728, "wire format");
struct Object { const void** vtable; };
static void* entry;
static const Input* request;
static Output* result;
static void* clock_object;
static void* manager_object;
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
static Word __stdcall clock_index(void* self, Word group) {
    if (self != clock_object) valid = false;
    record(1, &group, 1);
    return request->clock_index;
}
static Word __fastcall scene_clock(void* self, void*) {
    if (self != scene_object) valid = false;
    const Word value = ++scene_counter;
    record(2, &value, 1);
    return value;
}
static void __stdcall manager_context(void* self, Word id, const Word* context) {
    if (self != manager_object || !context) { valid = false; return; }
    const Word values[] = {context[0], context[1], id};
    record(3, values, 3);
}

static bool invoke(const Input& in, Output& out) {
    if (in.row[3] != 14 || in.mode > 2 || ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80)) return false;
    std::memset(&out, 0, sizeof(out));
    const void* manager_vtable[14]{};
    const void* clock_vtable[15]{};
    const void* scene_vtable[10]{};
    manager_vtable[13] = reinterpret_cast<void*>(manager_context);
    clock_vtable[14] = reinterpret_cast<void*>(clock_index);
    scene_vtable[9] = reinterpret_cast<void*>(scene_clock);
    Object manager{manager_vtable}, clock{clock_vtable}, scene{scene_vtable};
    manager_object = &manager; clock_object = &clock; scene_object = &scene;
    Word group_data[26] = {1};
    std::memcpy(group_data + 1, in.row, 100);
    const Word* groups[] = {group_data};
    const Word values[] = {in.group_value};
    std::array<Word, 0x620 / 4> owner;
    std::memset(owner.data(), 0xa5, sizeof(owner));
    owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    owner[0x20 / 4] = reinterpret_cast<Word>(&clock);
    owner[0x3c / 4] = in.manager ? reinterpret_cast<Word>(&manager) : 0;
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(values);
    owner[0x5e4 / 4] = in.serial;
    std::memcpy(reinterpret_cast<BYTE*>(owner.data()) + 0x378, in.conditions, 16);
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
    std::memcpy(out.conditions, reinterpret_cast<BYTE*>(owner.data()) + 0x378, 16);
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
