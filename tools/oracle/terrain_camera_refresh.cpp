// Isolated Terrain.dll RVA 0x551c0 with GOG's normal FastProc table.
// Run from the repository root in an x86 Native Tools command prompt.
// Terrain.dll: 499712 bytes, SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// Ngi32.dll: 253952 bytes, SHA-256 bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5.
// mkdir target\tmp
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\terrain_camera_refresh.cpp /Fe:target\tmp\terrain-camera-refresh.exe /Fo:target\tmp\terrain-camera-refresh.obj
// target\tmp\terrain-camera-refresh.exe "%FPARKAN_GOG_ROOT%\Terrain.dll"
// The first input's local matrix is from constructor-passive.json. The
// parent transforms and alternate callback replies are constructed inputs.
// Event words are (receiver ID << 16) | selector. ID 1 denotes the camera
// scene, IDs 2 and 3 the two mock parents. No image patches are applied.

#include "gog_camera.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = std::uint32_t;
using MatrixGetter = void (__stdcall*)(void*, Word, Word**);
static MatrixGetter original_scene;
static Word events[4], event_count;
alignas(16) static unsigned char host_fp[512], result_fp[512];
static unsigned short cw = 0x007f;
static Word csr = 0x1f80;

struct Parent {
    void** vtable;
    Word id, reserved[2];
    alignas(16) Word world[16];
};

static Parent* replacement;
static Word* returned_scene;
static bool alias_matrix;

static void append(Word selector, Word owner) {
    if (event_count < 4) events[event_count++] = (owner << 16) | selector;
}

static void __stdcall parent_matrix(void* self, Word selector, Word** out) {
    auto* parent = static_cast<Parent*>(self);
    append(selector, parent->id);
    *out = alias_matrix ? returned_scene : parent->world;
}

static void __stdcall scene_matrix(void* self, Word selector, Word** out) {
    append(selector, 1);
    original_scene(self, selector, out);
    returned_scene = *out;
    if (replacement) static_cast<Word*>(self)[8 / 4] = reinterpret_cast<Word>(replacement);
}

static void call_refresh(void* entry, Word* scene) {
    __asm {
        fxsave host_fp
        fninit
        fldcw cw
        ldmxcsr csr
        push scene
        call entry
        fxsave result_fp
        fxrstor host_fp
    }
}

static void print_matrix(const char* label, const Word* matrix) {
    std::printf(" %s=", label);
    for (unsigned i = 0; i < 16; ++i) std::printf("%s%08x", i ? "," : "", matrix[i]);
}

static void run(void* entry, void** scene_table, Parent& parent, const Word (&local)[16],
                const char* label, bool linked, Word dirty, Parent* next = nullptr,
                bool alias = false) {
    alignas(16) Word camera[0x1a4 / 4] = {};
    Word* scene = camera + 1;
    scene[0] = reinterpret_cast<Word>(scene_table);
    scene[8 / 4] = linked ? reinterpret_cast<Word>(&parent) : 0;
    scene[0x0c / 4] = 0xffffffff;
    std::memcpy(camera + 0x20 / 4, local, sizeof(local));
    for (unsigned i = 0; i < 16; ++i) camera[0x60 / 4 + i] = 0xa5500000 + i;
    scene[0x11c / 4] = dirty;
    replacement = next;
    alias_matrix = alias;
    returned_scene = nullptr;
    event_count = 0;
    std::printf("%s linked=%d dirty_before=%08x", label, int(linked), dirty);
    print_matrix("local", local);
    if (linked) print_matrix("parent", parent.world);
    if (next) print_matrix("replacement", next->world);
    print_matrix("world_before", camera + 0x60 / 4);
    call_refresh(entry, scene);
    print_matrix("world_after", camera + 0x60 / 4);
    const auto parent_after = linked ? reinterpret_cast<Parent*>(scene[8 / 4])->id : 0;
    std::printf(" dirty_after=%08x local_changed=%d parent_after=%u alias=%d events=", scene[0x11c / 4],
                std::memcmp(camera + 0x20 / 4, local, sizeof(local)) != 0, parent_after, int(alias));
    for (Word i = 0; i < event_count; ++i) std::printf("%s%08x", i ? "," : "", events[i]);
    const unsigned sw = unsigned(result_fp[2]) | (unsigned(result_fp[3]) << 8);
    Word final_csr;
    std::memcpy(&final_csr, result_fp + 24, 4);
    std::printf(" sw=%04x ftw=%02x csr=%08x\n", sw, unsigned(result_fp[4]), final_csr);
}

int wmain(int argc, wchar_t** argv) {
    static_assert(sizeof(void*) == 4, "x86 only");
    if (argc != 2) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::terrain));
    if (!image) return 2;
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"NGI32.dll"));
    if (!ngi) return 3;
    auto** fast = *reinterpret_cast<void***>(image + 0x640f8);
    auto* scene_original_table = reinterpret_cast<void**>(image + 0x66558);
    original_scene = reinterpret_cast<MatrixGetter>(scene_original_table[8]);
    if (reinterpret_cast<BYTE*>(original_scene) != image + 0x55110 || !fast) return 4;
    void* scene_table[9] = {};
    std::memcpy(scene_table, scene_original_table, sizeof(scene_table));
    scene_table[8] = reinterpret_cast<void*>(&scene_matrix);
    void* parent_table[9] = {};
    parent_table[8] = reinterpret_cast<void*>(&parent_matrix);
    auto* fast10 = reinterpret_cast<BYTE*>(fast[4]);
    std::printf("Terrain+551c0 g_FastProc[10]=Ngi32+%05x cw=%04x csr=%08x\n",
        unsigned(fast10 - ngi), unsigned(cw), csr);
    const Word local[16] = {
        0x00000000,0xbf7fff9b,0x00000000,0xb065f340,
        0x3f714dc8,0x00000000,0xbeaac770,0x3e40d100,
        0x3eaac7b3,0x00000000,0x3f714d69,0x3f4c7e10,
        0x00000000,0x00000000,0x00000000,0x3f800000
    };
    Parent parent = {parent_table, 2, {}, {
        0x3f400000,0x3e800000,0xbe000000,0x41200000,
        0xbf000000,0x3f800000,0x3f100000,0x41a00000,
        0x3e800000,0xbe400000,0x3f000000,0x41f00000,
        0x00000000,0x00000000,0x00000000,0x3f800000
    }};
    Parent next = {parent_table, 3, {}, {
        0x40000000,0,0,0x40400000,0,0x3f000000,0,0x40800000,
        0,0,0x3f800000,0x40a00000,0,0,0,0x3f800000
    }};
    run(image + 0x551c0, scene_table, parent, local, "captured_local_synthetic_parent", true, 1);
    run(image + 0x551c0, scene_table, parent, local, "clean_linked", true, 0);
    run(image + 0x551c0, scene_table, parent, local, "dirty_standalone", false, 1);
    run(image + 0x551c0, scene_table, parent, local, "reloaded_parent", true, 0x80000000, &next);
    run(image + 0x551c0, scene_table, parent, local, "aliased_inputs", true, 1, &next, true);
    return 0;
}
