// 32-bit Control.dll +14400 and +2800 simple dispatch fixtures.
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
    Word direct, group, count, clock_present, tail;
    Word conditions[4], motion[24], rows[4][25];
};
struct Output {
    Word motion[24], conditions[4], calls, arguments[4][3], unchanged;
};
static_assert(sizeof(Input) == 532 && sizeof(Output) == 168, "wire format");
static void* group_entry;
static void* reset_entry;
static void* clock_object;
static Output* result;
static bool valid;

static Word __stdcall clock_control(void* self, Word first, Word mode, Word last) {
    if (self != clock_object || result->calls >= 4) {
        valid = false;
        return 0;
    }
    Word* args = result->arguments[result->calls++];
    args[0] = first;
    args[1] = mode;
    args[2] = last;
    return 0xdeadbeef;
}

static bool invoke(const Input& in, Output& out) {
    if (in.direct > 1 || in.count > 4) return false;
    if (!in.direct) {
        for (unsigned i = 0; i < in.count; ++i) {
            const Word kind = in.rows[i][3];
            if (!(kind <= 2 || kind == 6 || kind == 9 || kind == 16 ||
                  (kind >= 22 && kind <= 26) || kind > 0x1b)) return false;
        }
    }
    std::memset(&out, 0, sizeof(out));
    const void* clock_vtable[9]{};
    clock_vtable[8] = reinterpret_cast<void*>(clock_control);
    struct Clock { const void** vtable; } clock{clock_vtable};
    clock_object = &clock;
    Word group_data[101]{};
    group_data[0] = in.count;
    std::memcpy(group_data + 1, in.rows, sizeof(in.rows));
    const Word* groups[] = {group_data};
    const Word times[] = {0};
    std::array<Word, 0x620 / 4> owner;
    std::memset(owner.data(), 0xa5, sizeof(owner));
    owner[0x20 / 4] = in.clock_present ? reinterpret_cast<Word>(&clock) : 0;
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(times);
    std::memcpy(owner.data() + 0x378 / 4, in.conditions, sizeof(in.conditions));
    std::memcpy(owner.data() + 0x1b4 / 4, in.motion, sizeof(in.motion));
    reinterpret_cast<BYTE*>(owner.data())[0x618] = static_cast<BYTE>(in.tail);
    const auto before = owner;
    Word* address = owner.data();
    Word* motion = owner.data() + 0x1b4 / 4;
    const Word group = in.group;
    result = &out;
    valid = true;
    if (in.direct) {
        __asm {
            mov ecx, motion
            call dword ptr [reset_entry]
        }
    } else {
        __asm {
            mov ecx, address
            push group
            call dword ptr [group_entry]
        }
    }
    std::memcpy(out.motion, owner.data() + 0x1b4 / 4, sizeof(out.motion));
    std::memcpy(out.conditions, owner.data() + 0x378 / 4, sizeof(out.conditions));
    const auto* a = reinterpret_cast<const BYTE*>(owner.data());
    const auto* b = reinterpret_cast<const BYTE*>(before.data());
    out.unchanged = 1;
    for (unsigned i = 0; i < sizeof(owner); ++i) {
        const bool motion_field = (i >= 0x1bc && i < 0x1e0) || (i >= 0x200 && i < 0x20c);
        if (a[i] != b[i] && !motion_field && i != 0x387) out.unchanged = 0;
    }
    return valid;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    if (!control) return 2;
    group_entry = control + 0x2800;
    reset_entry = control + 0x14400;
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
