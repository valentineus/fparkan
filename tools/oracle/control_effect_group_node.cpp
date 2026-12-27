// Native Control.dll +2800 type 7 boundary probe. The DLL's +10f30 and
// +11220 execute unchanged. Only the required clock interface is supplied.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <filesystem>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Clock { const void** vtable; };
static Clock* clock_object;
static Word calls, requested_group;
static bool valid;
alignas(16) static BYTE host_fp[512], final_fp[108];
static Word initial_csr, final_csr;
static void* entry;
static const WORD control_word = 0x007f;

static Word __stdcall clock_index(void* self, Word group) {
    if (self != clock_object) valid = false;
    ++calls;
    requested_group = group;
    return 0;
}

static bool run_case(BYTE stage_requested) {
    const void* clock_vtable[15]{};
    clock_vtable[14] = reinterpret_cast<void*>(clock_index);
    Clock clock{clock_vtable};
    clock_object = &clock;
    std::array<Word, 0x620 / 4> owner{};
    std::array<Word, 0x88 / 4> node{};
    Word row[26] = {1};
    row[1 + 3] = 7;
    row[1 + 4] = 0;
    const Word* groups[] = {row};
    const Word group_values[] = {0x12345678};
    owner[0x20 / 4] = reinterpret_cast<Word>(&clock);
    owner[0x450 / 4] = reinterpret_cast<Word>(groups);
    owner[0x454 / 4] = 1;
    owner[0x460 / 4] = reinterpret_cast<Word>(group_values);
    owner[0x55c / 4] = reinterpret_cast<Word>(node.data());
    owner[0x570 / 4] = 1;
    reinterpret_cast<BYTE*>(owner.data())[0x598] = stage_requested;
    reinterpret_cast<BYTE*>(owner.data())[0x618] = 0x80;
    // The amount delta at +0x590 is zero. The native +0x10f30
    // takes its zero branch. The single stage has no parent or effects.
    node[0x08 / 4] = 0x87654321;
    node[0x0c / 4] = 0x12345678;
    node[0x14 / 4] = 0x3f800000;
    const auto before = node;
    calls = 0; requested_group = 0; valid = true;
    initial_csr = 0x1f80;
    Word* address = owner.data();
    __asm {
        fxsave host_fp
        fninit
        fldcw word ptr [control_word]
        ldmxcsr initial_csr
        mov ecx, address
        push 0
        call dword ptr [entry]
        fnsave final_fp
        stmxcsr final_csr
        fxrstor host_fp
    }
    std::printf("stage=%u clock_calls=%u group=%08x node", unsigned(stage_requested), calls, requested_group);
    for (unsigned i = 0; i < node.size(); ++i)
        if (node[i] != before[i])
            std::printf(" +%03x:%08x->%08x", i * 4, before[i], node[i]);
    std::printf(" x87sw=%02x%02x tags=%02x%02x mxcsr=%08x tail=%02x\n",
        final_fp[5], final_fp[4], final_fp[9], final_fp[8], final_csr,
        reinterpret_cast<BYTE*>(owner.data())[0x387]);
    return valid && calls == 1 && requested_group == group_values[0] &&
        node[0x0c / 4] == (stage_requested ? node[0x08 / 4] : before[0x0c / 4]);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    if (!control) return 2;
    entry = control + 0x2800;
    const bool ok = run_case(0) && run_case(1);
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return ok ? 0 : 3;
}
