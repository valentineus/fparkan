// Terrain.dll 0x552e0/0x33050 and AniMesh.dll 0x17e00.
// Build with x86 MSVC /std:c++20 /EHsc /W4 /WX /Od /MT /arch:IA32.
#include "gog_animesh.h"
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = unsigned char;
using Invoke = W (__stdcall*)(void*, const W*, const W*, W, W*);
struct Scene { W* table; };
struct Fpu { W cw, sw, tw, refs[4]; B registers[80]; };
static_assert(sizeof(void*) == 4 && sizeof(Fpu) == 108);
constexpr unsigned Words = 27;

struct Fixture {
    std::array<W, 16> before{}, after{}, second_table{};
    Scene scene{before.data()}, second{second_table.data()};
    std::array<W, 13> building{};
    std::array<W, 3> a{0, 0x80000000, 0x7f801203}, b{0xff800000, 0x7fc0abcd, 1};
    std::array<W, 7> packet{};
    std::array<std::array<W, 3>, 2> events{};
    W mode{}, event_count{}, output_word{};
    W* output{};

    W token(Scene* s) const {
        if (s == &scene) return 1;
        if (s == &second) return 2;
        std::abort();
    }
    void event(W kind, Scene* s, W value) {
        if (event_count >= events.size()) std::abort();
        events[event_count++] = {kind, token(s), value};
    }
    void init(W m, Invoke mesh) {
        mode = m;
        before[0] = reinterpret_cast<W>(&query);
        before[15] = reinterpret_cast<W>(&poison);
        after[0] = reinterpret_cast<W>(&query);
        after[6] = reinterpret_cast<W>(&fallback);
        after[8] = reinterpret_cast<W>(&search);
        second_table[8] = reinterpret_cast<W>(&search);
        building[12] = reinterpret_cast<W>(&scene);
        // Replace the live underlying forwarding slot before invoking +0x33050.
        before[15] = reinterpret_cast<W>(mesh);
        output = (mode & 4) ? &a[1] : &output_word;
    }
    static Fixture* active;
    static W __fastcall query(Scene* receiver, W iid, Scene** output) {
        auto& f = *active;
        if (receiver != &f.scene || iid != 0x18 || *output != &f.scene) std::abort();
        f.event(1, receiver, iid);
        f.a[0] = 0xaabbccdd;
        f.b[2] = 0x7f812345;
        receiver->table = f.after.data();
        if (!(f.mode & 1)) *output = &f.second;
        return (f.mode & 2) ? 0 : 0x80000001;
    }
    static W __stdcall search(Scene* receiver, const W* query, W* output) {
        auto& f = *active;
        if (output != f.output || query == f.a.data() || query == f.b.data()) std::abort();
        f.event(2, receiver, output == &f.a[1]);
        std::memcpy(f.packet.data(), query, sizeof(f.packet));
        *output = 0x22334455;
        return 0x8000000d;
    }
    static W __stdcall fallback(Scene* receiver, W* output) {
        auto& f = *active;
        if (receiver != &f.scene || output != f.output) std::abort();
        f.event(3, receiver, output == &f.a[1]);
        *output = 0x99887766;
        return 0xfedcba98;
    }
    static void __stdcall poison() { std::abort(); }
};
Fixture* Fixture::active = nullptr;

static void run(const B* terrain, const B* mesh, W case_id, std::array<W, Words>& words, B* registers) {
    const W route = case_id / 16, mode = case_id % 16;
    if (route > 2) std::abort();
    const auto mesh_call = reinterpret_cast<Invoke>(const_cast<B*>(mesh + 0x17e00));
    Fixture f{};
    f.init(mode, mesh_call);
    const W* from = f.a.data();
    const W* to = (mode & 8) ? f.a.data() : f.b.data();
    if ((mode & 2) && (mode & 8)) from = to = nullptr;
    const auto invoke = route == 0 ? reinterpret_cast<Invoke>(const_cast<B*>(terrain + 0x552e0)) :
        route == 1 ? mesh_call : reinterpret_cast<Invoke>(const_cast<B*>(terrain + 0x33050));
    void* scene = route == 2 ? static_cast<void*>(f.building.data()) : static_cast<void*>(&f.scene);
    const Fpu reset{0x007f, 0, 0xffff, {}, {}};
    Fpu saved{}, before{}, after{};
    W one = 0x3f800000, negative_zero = 0x80000000, result;
    Fixture::active = &f;
    __asm { fnsave [saved] }
    // FNINIT marks registers empty but preserves their bytes. Seed those bytes
    // explicitly to match the initial Rust X87Stack image.
    __asm { frstor [reset] }
    __asm { fld dword ptr [one] }
    __asm { fld dword ptr [negative_zero] }
    __asm { fnsave [before] }
    __asm { frstor [before] }
    result = invoke(scene, from, to, 0x80000000, f.output);
    __asm { fnsave [after] }
    __asm { frstor [saved] }
    Fixture::active = nullptr;
    words.fill(0);
    words[0] = result; words[1] = f.event_count;
    for (W i = 0; i < f.event_count; ++i)
        for (W j = 0; j < 3; ++j) words[2 + 3 * i + j] = f.events[i][j];
    for (W i = 0; i < 7; ++i) words[8 + i] = f.packet[i];
    for (W i = 0; i < 3; ++i) { words[15 + i] = f.a[i]; words[18 + i] = f.b[i]; }
    words[21] = *f.output;
    words[22] = f.scene.table == f.after.data();
    words[23] = f.token(reinterpret_cast<Scene*>(f.building[12]));
    words[24] = f.output == &f.a[1];
    words[25] = after.sw & 0xffff; words[26] = after.tw & 0xffff;
    std::memcpy(registers, after.registers, 80);
    if ((after.cw & 0xffff) != (before.cw & 0xffff)) std::abort();
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const auto* terrain = reinterpret_cast<const B*>(load_gog_camera_image(argv[1], GogCameraImage::terrain));
    const auto* mesh = reinterpret_cast<const B*>(load_gog_animesh_image(argv[2]));
    if (!terrain || !mesh) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        W case_id;
        const auto n = std::fread(&case_id, 1, sizeof(case_id), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(case_id)) return 5;
        std::array<W, Words> words{}; B registers[80]{};
        run(terrain, mesh, case_id, words, registers);
        if (std::fwrite(words.data(), 1, sizeof(words), stdout) != sizeof(words) ||
            std::fwrite(registers, 1, sizeof(registers), stdout) != sizeof(registers)) return 6;
    }
}
