// 32-bit Control.dll +2800 effect manager virtual-slot fixtures.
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
struct Input { Word group, count, manager, tail, conditions[4], rows[4][25]; };
struct Output { Word conditions[4], calls, events[4][3], unchanged; };
static_assert(sizeof(Input) == 432 && sizeof(Output) == 72, "wire format");
static void* entry;
static void* manager_object;
static Output* result;
static bool valid;

static void record(void* self, Word slot, Word id, Word argument) {
    if (self != manager_object || result->calls >= 4) { valid = false; return; }
    Word* event = result->events[result->calls++];
    event[0] = slot;
    event[1] = id;
    event[2] = argument;
}
template<Word Slot> static void __stdcall slot(void* self, Word id) {
    record(self, Slot, id, 0);
}
static void __stdcall slot_2c(void* self, Word id, Word argument) {
    record(self, 0x2c, id, argument);
}

static bool invoke(const Input& in, Output& out) {
    if (in.count > 4) return false;
    for (unsigned i = 0; i < in.count; ++i) {
        const Word kind = in.rows[i][3];
        if (!(kind == 8 || kind == 10 || kind == 11 || kind == 18 || kind == 19 ||
              kind == 6 || kind == 9 || kind == 16 || (kind >= 22 && kind <= 26) || kind > 0x1b))
            return false;
    }
    std::memset(&out, 0, sizeof(out));
    const void* vtable[17]{};
    vtable[0x18 / 4] = reinterpret_cast<void*>(slot<0x18>);
    vtable[0x2c / 4] = reinterpret_cast<void*>(slot_2c);
    vtable[0x30 / 4] = reinterpret_cast<void*>(slot<0x30>);
    vtable[0x3c / 4] = reinterpret_cast<void*>(slot<0x3c>);
    vtable[0x40 / 4] = reinterpret_cast<void*>(slot<0x40>);
    struct Manager { const void** vtable; } manager{vtable};
    manager_object = &manager;
    Word group_data[101]{};
    group_data[0] = in.count;
    std::memcpy(group_data + 1, in.rows, sizeof(in.rows));
    const Word* groups[] = {group_data, group_data, group_data};
    const Word times[] = {0x12345678, 0x10203040, 0xffff0001};
    std::array<Word, 0x620 / 4> owner;
    std::memset(owner.data(), 0xa5, sizeof(owner));
    owner[0x3c / 4] = in.manager ? reinterpret_cast<Word>(&manager) : 0;
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 3;
    owner[0x460 / 4] = reinterpret_cast<Word>(times);
    std::memcpy(owner.data() + 0x378 / 4, in.conditions, sizeof(in.conditions));
    reinterpret_cast<BYTE*>(owner.data())[0x618] = static_cast<BYTE>(in.tail);
    const auto before = owner;
    Word* address = owner.data();
    const Word group = in.group;
    result = &out;
    valid = true;
    __asm {
        mov ecx, address
        push group
        call dword ptr [entry]
    }
    std::memcpy(out.conditions, owner.data() + 0x378 / 4, sizeof(out.conditions));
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
