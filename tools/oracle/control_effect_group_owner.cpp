// 32-bit Control.dll +2800 types 15 and 17. Only external interfaces are supplied.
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
    Word tail, serial, group, group_value, target, owner_class, flags, clock_offset;
    Word clock, selector, scheduled, link_active, link, replacement, mode, mxcsr;
};
struct Event { Word words[19]; };
struct Output {
    Event events[8]; Word count, serial; BYTE conditions[16];
    Word link, selector, scheduled, link_active, status, tags;
    BYTE st[8][10]; Word mxcsr, unchanged;
};
static_assert(sizeof(Input) == 180 && sizeof(Output) == 744, "wire format");
struct Object { const void** vtable; };
static void* entry;
static const Input* request;
static Output* result;
static Word* owner_link;
static void* target_object;
static Word link_vtable;
static bool valid;
alignas(16) static BYTE host_fp[512], initial_fp[108], final_fp[108];
static Word initial_csr, final_csr;
static void put16(BYTE* p, unsigned v) { p[0] = static_cast<BYTE>(v); p[1] = static_cast<BYTE>(v >> 8); }
static Word get16(const BYTE* p) { return p[0] | (Word(p[1]) << 8); }
static void record(Word kind, Word a, Word b, Word c, Word d = 0, Word e = 0) {
    if (result->count >= 8) { valid = false; return; }
    auto& event = result->events[result->count++];
    event.words[0] = kind; event.words[1] = a; event.words[2] = b; event.words[3] = c;
    event.words[4] = d; event.words[5] = e;
}
static void __fastcall schedule(void* self, Word selector, const Word* payload) {
    if (self != target_object || !payload) { valid = false; return; }
    const auto* owner = reinterpret_cast<const Word*>(reinterpret_cast<const BYTE*>(owner_link) - 4);
    record(1, selector, payload[0], payload[1], owner[0x550 / 4], owner[0x59c / 4]);
}
static void __stdcall release_link(Word* link) {
    if (link != owner_link) { valid = false; return; }
    const auto* owner = reinterpret_cast<const BYTE*>(link) - 4;
    record(2, *link == link_vtable ? 1 : *link, owner[0x5b0], 0);
    *link = request->replacement;
}
static bool invoke(const Input& in, Output& out) {
    if ((in.row[3] != 15 && in.row[3] != 17) || in.mode > 2 || in.link > 1 ||
        (in.row[3] == 17 && !in.link) ||
        ((in.mxcsr & ~0x3fu) != 0x1f80 && (in.mxcsr & ~0x3fu) != 0x9f80)) return false;
    std::memset(&out, 0, sizeof(out));
    const void* target_vtable[3]{}; target_vtable[2] = reinterpret_cast<void*>(schedule);
    const void* owner_vtable[8]{}; owner_vtable[7] = reinterpret_cast<void*>(release_link);
    Object target{target_vtable}; target_object = &target;
    link_vtable = reinterpret_cast<Word>(owner_vtable);
    Word group_data[26] = {1}; std::memcpy(group_data + 1, in.row, 100);
    const Word* groups[] = {group_data}; const Word values[] = {in.group_value};
    std::array<Word, 0x620 / 4> owner{};
    owner[0x04 / 4] = in.link ? link_vtable : 0;
    owner[0x34 / 4] = in.target ? reinterpret_cast<Word>(&target) : 0;
    owner[0x50 / 4] = in.owner_class; owner[0x104 / 4] = in.flags;
    owner[0xe4 / 4] = in.clock_offset; owner[0x4b8 / 4] = in.clock;
    owner[0x550 / 4] = in.selector; owner[0x59c / 4] = in.scheduled;
    owner[0x450 / 4] = reinterpret_cast<Word>(groups); owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(values); owner[0x5e4 / 4] = in.serial;
    auto* raw = reinterpret_cast<BYTE*>(owner.data());
    std::memcpy(raw + 0x378, in.conditions, 16); raw[0x618] = static_cast<BYTE>(in.tail);
    raw[0x5b0] = static_cast<BYTE>(in.link_active);
    const auto before = owner;
    std::memset(initial_fp, 0, sizeof(initial_fp)); put16(initial_fp, 0x007f);
    put16(initial_fp + 4, in.mode == 0 ? 0 : in.mode == 1 ? 0x3800 : 0x3020);
    put16(initial_fp + 8, in.mode == 0 ? 0xffff : in.mode == 1 ? 0x3fff : 0x0fff);
    const BYTE one_half[10] = {0,0,0,0,0,0,0,0xc0,0xff,0x3f};
    const BYTE negative[10] = {0,0,0,0,0,0,0,0x90,0x00,0xc0};
    if (in.mode == 1) std::memcpy(initial_fp + 28, one_half, 10);
    if (in.mode == 2) {
        std::memcpy(initial_fp + 28, negative, 10); std::memcpy(initial_fp + 38, one_half, 10);
    }
    initial_csr = in.mxcsr; result = &out; request = &in;
    owner_link = owner.data() + 1; valid = true;
    Word* address = owner.data(); const Word group = in.group;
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
    out.serial = owner[0x5e4 / 4]; std::memcpy(out.conditions, raw + 0x378, 16);
    out.link = owner[0x04 / 4] == link_vtable ? 1 : owner[0x04 / 4];
    out.selector = owner[0x550 / 4]; out.scheduled = owner[0x59c / 4];
    out.link_active = raw[0x5b0]; out.status = get16(final_fp + 4); out.tags = get16(final_fp + 8);
    std::memcpy(out.st, final_fp + 28, sizeof(out.st)); out.mxcsr = final_csr;
    const auto* previous = reinterpret_cast<const BYTE*>(before.data());
    out.unchanged = 1;
    for (unsigned i = 0; i < sizeof(owner); ++i) {
        const bool written = (i >= 4 && i < 8) || i == 0x387 ||
            (i >= 0x550 && i < 0x554) || (i >= 0x59c && i < 0x5a0) || i == 0x5b0;
        if (!written && raw[i] != previous[i]) out.unchanged = 0;
    }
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
        Input input; const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input)) return 4;
        Output output;
        if (!invoke(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 6 : 0;
}
