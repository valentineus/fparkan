// 32-bit Control.dll +2800 type 12 and 13 coordinate conversion fixtures.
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
struct Input { Word group, count, mode, mxcsr, tail, conditions[4], rows[4][25]; };
struct Output {
    Word events[4][4], calls, conditions[4], status, tags;
    BYTE st[8][10];
    Word mxcsr, unchanged;
};
static_assert(sizeof(Input) == 436 && sizeof(Output) == 180, "wire format");
static void* entry;
static void* owner_object;
static Output* result;
static bool valid;
alignas(16) static BYTE host_fp[512], initial_fp[108], final_fp[108];
static Word initial_csr, final_csr;
static void put16(BYTE* p, unsigned v) { p[0] = static_cast<BYTE>(v); p[1] = static_cast<BYTE>(v >> 8); }
static Word get16(const BYTE* p) { return p[0] | (Word(p[1]) << 8); }

template<Word Slot> static void __stdcall coordinate(void* self, const Word* xyz) {
    if (self != owner_object || result->calls >= 4) { valid = false; return; }
    Word* event = result->events[result->calls++];
    event[0] = Slot;
    std::memcpy(event + 1, xyz, 12);
}

static bool invoke(const Input& in, Output& out) {
    if (in.count > 4 || in.mode > 2 || ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80)) return false;
    for (unsigned i = 0; i < in.count; ++i) {
        const Word kind = in.rows[i][3];
        if (!(kind == 12 || kind == 13 || kind == 6 || kind == 9 || kind == 16 ||
              (kind >= 22 && kind <= 26) || kind > 0x1b)) return false;
    }
    std::memset(&out, 0, sizeof(out));
    const void* vtable[5]{};
    vtable[3] = reinterpret_cast<void*>(coordinate<0x0c>);
    vtable[4] = reinterpret_cast<void*>(coordinate<0x10>);
    Word group_data[101]{};
    group_data[0] = in.count;
    std::memcpy(group_data + 1, in.rows, sizeof(in.rows));
    const Word* groups[] = {group_data, group_data, group_data};
    const Word times[] = {0, 0, 0};
    std::array<Word, 0x620 / 4> owner;
    std::memset(owner.data(), 0xa5, sizeof(owner));
    owner[0] = reinterpret_cast<Word>(vtable);
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 3;
    owner[0x460 / 4] = reinterpret_cast<Word>(times);
    std::memcpy(owner.data() + 0x378 / 4, in.conditions, sizeof(in.conditions));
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
    owner_object = owner.data();
    result = &out;
    valid = true;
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
    std::memcpy(out.conditions, owner.data() + 0x378 / 4, sizeof(out.conditions));
    out.status = get16(final_fp + 4);
    out.tags = get16(final_fp + 8);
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
    if (!control || *reinterpret_cast<Word*>(control + 0x3b238) != 0x3a83126f) return 2;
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
