// Control +0x28c40 with a registered mesh using AniMesh +0x6f70 and +0x1320.
// The position receiver and registration-only object methods are fixture callbacks.
#include "gog_animesh.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <filesystem>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Query = Word (__fastcall*)(void*, Word, Word*);
using QueueGet = void* (__cdecl*)();
using Register = Word (__stdcall*)(void*, void*, Word, const char*, const char*, Word);
using Locate = void* (__thiscall*)(void*, Word*);
constexpr Word target_id = 0x13000000;
constexpr std::array<Word, 3> point{0x3f800000, 0xc0200000, 0x80000000};
constexpr std::array<Word, 3> translation{0x3f000000, 0x80000000, 0x40400000};
constexpr std::array<Word, 3> initial{0x3f000000, 0x80000000, 0x7fc01234};

struct Fixture {
    std::array<Word, 0x40 / 4> mesh{};
    std::array<Word, 0x800 / 4> scene{};
    std::array<Word, 12> methods{};
    std::array<Word, 1> scene_methods{};
    std::array<Word, 4> position_methods{};
    std::array<Word, 1> position{};
    std::array<Word, 16> matrix{};
    std::array<Word, 16> reply{};
    Query mesh_query{};
    bool active{};
};
static Fixture* current;
static void check(bool condition) { if (!condition) std::abort(); }
static Word __fastcall query(void* self, Word iid, Word* out) {
    auto& f = *current;
    check(self == f.mesh.data());
    if (!f.active) return 0;
    check(iid == 0x20 && *out == 0);
    const Word result = f.mesh_query(self, iid, out);
    f.reply[4] = 1;
    f.reply[5] = result;
    f.reply[6] = *out == reinterpret_cast<Word>(f.position.data()) ? 1 : 0;
    check(*out == 0 || f.reply[6] == 1);
    return result;
}
static Word __fastcall object_id(Word* self) { return self[1]; }
static void __stdcall set_id(Word* self, Word id) { self[1] = id; }
static Word __fastcall object_kind(void*) { return 3; }
static void __stdcall world_translation(void* self, Word selector, const Word** out) {
    auto& f = *current;
    check(self == f.mesh.data() && selector == 2);
    f.reply[7] = 1;
    *out = f.matrix.data();
}
static void __fastcall position(void* self, const Word* key, Word count, Word* out,
                                const BYTE* descriptor) {
    auto& f = *current;
    check(self == f.position.data() && count == 2);
    const auto control = reinterpret_cast<Word>(GetModuleHandleW(L"Control.dll"));
    const Word offset = reinterpret_cast<Word>(descriptor) - control;
    check(offset == 0x48000 || offset == 0x48110);
    f.reply[8] = 1;
    f.reply[9] = key[0];
    f.reply[10] = key[1];
    f.reply[11] = offset == 0x48110 ? 1 : 0;
    std::memcpy(out, point.data(), sizeof(point));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto mesh_dll = load_gog_animesh_image(argv[1]);
    const auto world = GetModuleHandleW(L"World3D.dll");
    const auto control = GetModuleHandleW(L"Control.dll");
    if (!mesh_dll || !world || !control) return 3;
    const auto create_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "CreateQueue"));
    const auto get_queue = reinterpret_cast<QueueGet>(GetProcAddress(world, "GetQueue"));
    if (!create_queue || !get_queue) return 4;
    void* queue = create_queue();
    if (!queue || queue != get_queue()) return 5;
    const auto* table = *static_cast<const Word* const*>(queue);
    if (table[2] != reinterpret_cast<Word>(world) + 0x55f0 ||
        table[0x2c / 4] != reinterpret_cast<Word>(world) + 0x7860) return 6;
    const auto register_target = reinterpret_cast<Register>(table[2]);
    const auto locate = reinterpret_cast<Locate>(reinterpret_cast<Word>(control) + 0x28c40);
    Fixture f;
    current = &f;
    f.mesh_query = reinterpret_cast<Query>(reinterpret_cast<Word>(mesh_dll) + 0x6f70);
    f.scene_methods[0] = reinterpret_cast<Word>(mesh_dll) + 0x1320;
    f.scene[0] = reinterpret_cast<Word>(f.scene_methods.data());
    f.position_methods[0x0c / 4] = reinterpret_cast<Word>(position);
    f.position[0] = reinterpret_cast<Word>(f.position_methods.data());
    f.methods[0] = reinterpret_cast<Word>(query);
    f.methods[0x20 / 4] = reinterpret_cast<Word>(world_translation);
    f.methods[0x24 / 4] = reinterpret_cast<Word>(object_id);
    f.methods[0x28 / 4] = reinterpret_cast<Word>(set_id);
    f.methods[0x2c / 4] = reinterpret_cast<Word>(object_kind);
    f.mesh[0] = reinterpret_cast<Word>(f.methods.data());
    f.mesh[6] = reinterpret_cast<Word>(f.scene.data());
    f.matrix[3] = translation[0]; f.matrix[7] = translation[1]; f.matrix[11] = translation[2];
    if (!register_target(queue, f.mesh.data(), 0, nullptr, nullptr, 0) || f.mesh[1] != target_id)
        return 7;
    const std::array<std::array<Word, 3>, 6> cases{{
        {0, 7, 1}, {target_id, 7, 1}, {target_id, 0xfffffffe, 1},
        {target_id, 0xffffffff, 1}, {target_id, 7, 0}, {target_id, 0xfffffffe, 0}
    }};
    for (const auto& input : cases) {
        f.reply.fill(0);
        f.scene[(0x198 + 0x20 * 4) / 4] = input[2] ? reinterpret_cast<Word>(f.position.data()) : 0;
        std::array<Word, 0x48 / 4> owner{};
        owner[0x40 / 4] = reinterpret_cast<Word>(queue);
        std::array<Word, 0xf0 / 4> device{};
        device[0x3c / 4] = reinterpret_cast<Word>(owner.data());
        device[0x94 / 4] = input[0]; device[0x98 / 4] = input[1];
        auto destination = initial;
        f.active = true;
        void* result = locate(device.data(), destination.data());
        f.active = false;
        if (result && result != f.mesh.data()) return 8;
        f.reply[0] = result ? 1 : 0;
        std::copy(destination.begin(), destination.end(), f.reply.begin() + 1);
        std::copy(input.begin(), input.end(), f.reply.begin() + 12);
        if (std::fwrite(f.reply.data(), sizeof(f.reply), 1, stdout) != 1) return 9;
    }
    FreeLibrary(mesh_dll);
    return std::fflush(stdout) ? 10 : 0;
}
