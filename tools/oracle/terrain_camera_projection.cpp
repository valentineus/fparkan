// Isolated GOG Terrain.dll camera projection calls. No image patches or game process.
// Run in an x86 Native Tools prompt from the repository root.
// mkdir target\tmp\terrain-camera-projection
// Get-FileHash -Algorithm SHA256 'C:\GOG Games\Parkan - Iron Strategy\Terrain.dll'
// Expected af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// cl /nologo /O2 /W4 /WX /MT /EHsc tools\oracle\terrain_camera_projection.cpp /Fe:target\tmp\terrain-camera-projection\probe.exe /Fo:target\tmp\terrain-camera-projection\probe.obj
// .\target\tmp\terrain-camera-projection\probe.exe "C:\GOG Games\Parkan - Iron Strategy\Terrain.dll"
#include <windows.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

static_assert(sizeof(void*) == 4, "Build with the x86 compiler");
using Word = std::uint32_t;
struct Fx {
    Word cw, sw, tw, pointers[4];
    unsigned char st[8][10];
};
static_assert(sizeof(Fx) == 108, "x87 save image");
static Word owner[0x1a4 / 4], child[0x2ac / 4];
static Word expected_owner[0x1a4 / 4], expected_child[0x2ac / 4];
static Fx before, after;
static HMODULE terrain;

#define CHECK(x) do { if (!(x)) { \
    std::fprintf(stderr, "line %d: %s (win32 %lu)\n", __LINE__, #x, GetLastError()); \
    std::exit(1); \
} } while (0)

static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word image(Word rva) { return address(terrain) + rva; }
static Word slot(Word table, Word offset, Word rva) {
    const auto entry = *reinterpret_cast<const Word*>(image(table + offset));
    CHECK(entry == image(rva));
    return entry;
}

// All three entries use stdcall (owner, second argument). Save the entire
// x87 image at each boundary, then restore it for the following call.
static Word invoke(Word entry, Word self, Word second) {
    Word result;
    __asm {
        lea eax, before
        frstor [eax]
        push second
        push self
        call entry
        mov result, eax
        lea eax, after
        fnsave [eax]
    }
    before = after;
    return result;
}

static void emit(const char* name, const char* stage, Word result) {
    // Results are normalized to owner=0, vtable RVA, or component=1.
    CHECK((after.cw & 0xffff) == 0x007f);
    std::printf("%s %s %08x %04x %04x %04x", name, stage, result,
                after.cw & 0xffff, after.sw & 0xffff, after.tw & 0xffff);
    for (const auto& reg : after.st) {
        std::printf(" ");
        for (auto byte : reg) std::printf("%02x", unsigned(byte));
    }
    std::puts("");
}

static void check_arrays() {
    CHECK(std::memcmp(owner, expected_owner, sizeof owner) == 0);
    CHECK(std::memcmp(child, expected_child, sizeof child) == 0);
}

static void run(const char* name, Word near_bits, Word far_bits, Word fov,
                Word old_near, Word old_far, Word old_fov, Word projection) {
    // Coefficients come from the tag-4 camera and the observed startup scene.
    // Other descriptor and object words are independent initialized sentinels.
    for (unsigned i = 0; i < sizeof owner / sizeof *owner; ++i)
        owner[i] = 0x77880000 + i;
    for (unsigned i = 0; i < sizeof child / sizeof *child; ++i)
        child[i] = 0x88990000 + i;
    owner[0] = image(0x665b4);
    owner[0x19c / 4] = address(child);
    child[0] = image(0x66344);
    child[0x288 / 4] = 1;
    child[0x234 / 4] = old_fov;
    const Word descriptor[] = {0x41200000, 0xc0200000, 0x3f400000,
        old_near, old_far, fov, 0x3f000000, 0x3f800000};
    std::memcpy(owner + 0x13c / 4, descriptor, sizeof descriptor);
    std::memcpy(expected_owner, owner, sizeof owner);
    std::memcpy(expected_child, child, sizeof child);
    before = {};
    before.cw = 0x007f;
    before.tw = 0xffff;

    const Word s = invoke(slot(0x665b4, 0x8c, 0x4fae0), address(owner), fov);
    CHECK(s == address(owner));
    expected_owner[0x180 / 4] = fov;
    check_arrays();
    emit(name, "S", 0);

    struct Guarded { Word head, out[8], tail; } output;
    for (auto& value : output.out) value = 0xaabbccdd;
    output.head = 0x11223344;
    output.tail = 0x55667788;
    const Word g = invoke(slot(0x665b4, 0x1c, 0x4f5f0), address(owner), address(output.out));
    CHECK(g == ((image(0x66344) & ~Word(255)) | 1));
    expected_owner[0x150 / 4] = old_fov;
    CHECK(output.head == 0x11223344 && output.tail == 0x55667788);
    CHECK(std::memcmp(output.out, expected_owner + 0x13c / 4, sizeof output.out) == 0);
    check_arrays();
    emit(name, "G", 0x66301);

    Word input[8], saved[8];
    std::memcpy(input, output.out, sizeof input);
    input[3] = near_bits;
    input[4] = far_bits;
    input[5] = fov;
    std::memcpy(saved, input, sizeof saved);
    const Word p = invoke(slot(0x665b4, 0x18, 0x4f5a0), address(owner), address(input));
    CHECK(p == ((address(child) & ~Word(255)) | 1));
    std::memcpy(expected_owner + 0x13c / 4, saved, sizeof saved);
    expected_owner[0x15c / 4] = projection;
    expected_child[0x234 / 4] = fov;
    CHECK(output.head == 0x11223344 && output.tail == 0x55667788);
    CHECK(std::memcmp(input, saved, sizeof saved) == 0);
    CHECK(std::memcmp(output.out, expected_owner + 0x13c / 4, 3 * sizeof(Word)) == 0);
    CHECK(output.out[3] == old_near && output.out[4] == old_far && output.out[5] == old_fov);
    CHECK(output.out[6] == descriptor[6] && output.out[7] == descriptor[7]);
    check_arrays();
    emit(name, "P", 1);
    std::printf("%s owner near=%08x far=%08x fov=%08x projection=%08x scalar=%08x\n",
        name, owner[0x148 / 4], owner[0x14c / 4], owner[0x150 / 4],
        owner[0x15c / 4], owner[0x180 / 4]);
}

int wmain(int argc, wchar_t** argv) {
    CHECK(argc == 2);
    terrain = LoadLibraryExW(argv[1], nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CHECK(terrain);
    run("tag4", 0x3dcccccd, 0x447a0000, 0x3fa66666, 0x3e4ccccd, 0x461c4000, 0x3fd9999a, 0x3e00a132);
    run("scene", 0x3e4ccccd, 0x461c4000, 0x3fd9999a, 0x3dcccccd, 0x447a0000, 0x3fa66666, 0x3e9b27ce);
    std::puts("OK owner/component/output guards, return values and x87 control");
    CHECK(FreeLibrary(terrain));
}
