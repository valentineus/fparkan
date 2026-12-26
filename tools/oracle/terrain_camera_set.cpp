// Isolated Terrain.dll RVA 0x54c70 with synthetic, bounded scene objects.
// Terrain.dll: 499712 bytes, SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// In an x86 Native Tools command prompt from the repository root:
// mkdir target\tmp
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\terrain_camera_set.cpp /Fe:target\tmp\terrain-camera-set.exe /Fo:target\tmp\terrain-camera-set.obj
// target\tmp\terrain-camera-set.exe "%FPARKAN_GOG_ROOT%\Terrain.dll" > target\tmp\terrain-camera-set.txt
// Set FPARKAN_TERRAIN_CAMERA_SET_ORACLE to the generated text file for Rust replay.
// All matrices are constructed raw words.

#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using Word = std::uint32_t;
using Matrix = std::array<Word, 16>;
using Query = Word (__fastcall*)(void*, Word, void**);
using Invalidate = Word (__stdcall*)(void*);
using SetMatrix = Word (__stdcall*)(void*, Word, const Word*);

enum class Behavior { plain, change_links, make_dirty, make_clean, detach, clear_joint };
enum class Request { other, local, world, signed_zero };

struct Scenario {
    const char* name;
    Word selector, dirty, joint, parent, count;
    BYTE guard;
    Request request;
    Behavior behavior;
};

struct Event {
    char kind;
    Word receiver, source, code;
    Word dirty, guard, local_first, local_last;
};

struct Fixture {
    std::array<Word, 0x1a4 / 4> camera{};
    struct Object { void** vtable; } objects[6]{};
    Word first_list[2]{}, second_list[2]{};
    std::array<Event, 16> events{};
    size_t event_count{};
    Behavior behavior;
    BYTE* guard;
    Query query;
    Invalidate invalidate;

    Word* scene() { return camera.data() + 1; }

    Word address(Word id) {
        if (!id) return 0;
        return id == 1 ? reinterpret_cast<Word>(scene()) : reinterpret_cast<Word>(&objects[id - 2]);
    }

    Word identity(Word address_value) {
        for (Word id = 0; id <= 7; ++id) if (address(id) == address_value) return id;
        std::abort();
    }

    void set_links(Word parent, Word list, Word count) {
        scene()[0x08 / 4] = address(parent);
        scene()[0x10 / 4] = list;
        scene()[0x14 / 4] = count;
    }

    void append(char kind, void* receiver, void* source = nullptr, Word code = 0) {
        if (event_count >= events.size()) std::abort();
        events[event_count++] = {kind, identity(reinterpret_cast<Word>(receiver)),
                                identity(reinterpret_cast<Word>(source)), code, scene()[0x11c / 4],
                                *guard, scene()[0x1c / 4], scene()[0x58 / 4]};
    }

    Word list_identity() {
        const auto address_value = scene()[0x10 / 4];
        if (!address_value) return 0;
        if (address_value == reinterpret_cast<Word>(first_list)) return 0x1000;
        if (address_value == reinterpret_cast<Word>(second_list)) return 0x2000;
        std::abort();
    }
};

static Fixture* active;

static Word __fastcall query(void* self, Word iid, void** out) {
    auto& f = *active;
    f.append('q', self, nullptr, iid);
    const auto eax = f.query(self, iid, out);
    if (f.behavior == Behavior::change_links) *out = reinterpret_cast<void*>(f.address(2));
    if (f.behavior == Behavior::make_dirty) f.scene()[0x11c / 4] = 0x80000005;
    if (f.behavior == Behavior::make_clean) f.scene()[0x11c / 4] = 0;
    if (f.behavior == Behavior::detach) f.scene()[0x08 / 4] = 0;
    if (f.behavior == Behavior::clear_joint) f.scene()[0x0c / 4] = 0xffffffff;
    return eax;
}

static Word __stdcall notify(void* self, void* source, Word event) {
    auto& f = *active;
    f.append('n', self, source, event);
    if (f.behavior == Behavior::change_links) {
        const Word id = f.identity(reinterpret_cast<Word>(self));
        if (id == 2 && event == 8) f.set_links(4, reinterpret_cast<Word>(f.first_list), 2);
        if (id == 5 && event == 4) f.set_links(4, reinterpret_cast<Word>(f.second_list), 2);
        if (id == 2 && event == 9) f.set_links(3, reinterpret_cast<Word>(f.second_list), 2);
        if (id == 6 && event == 5) f.scene()[0x14 / 4] = 0xfffffffe;
    }
    return 0x83310000 | event;
}

static Word __stdcall invalidate(void* self) {
    auto& f = *active;
    f.append('d', self);
    if (self == f.scene()) return f.invalidate(self);
    if (f.behavior == Behavior::change_links && self == reinterpret_cast<void*>(f.address(6))) {
        f.set_links(4, reinterpret_cast<Word>(f.first_list), 1);
    }
    return 0x47720000;
}

static void print_matrix(const char* field, const Word* value) {
    std::printf(" %s=", field);
    for (size_t i = 0; i < 16; ++i) std::printf("%s%08x", i ? "," : "", value[i]);
}

static void run(const Scenario& s, BYTE* image) {
    void* scene_table[21]{};
    void* object_table[21]{};
    scene_table[0] = reinterpret_cast<void*>(&query);
    scene_table[0x1c / 4] = image + 0x54c70;
    scene_table[0x30 / 4] = object_table[0x30 / 4] = reinterpret_cast<void*>(&invalidate);
    scene_table[0x50 / 4] = object_table[0x50 / 4] = reinterpret_cast<void*>(&notify);
    Fixture f{};
    f.behavior = s.behavior;
    f.guard = image + 0x73994;
    f.query = reinterpret_cast<Query>(image + 0x4fe40);
    f.invalidate = reinterpret_cast<Invalidate>(image + 0x55280);
    active = &f;
    for (auto& object : f.objects) object.vtable = object_table;
    f.first_list[0] = f.address(5);
    f.first_list[1] = f.address(6);
    f.second_list[0] = f.address(6);
    f.second_list[1] = f.address(7);
    Word* scene = f.scene();
    f.camera[0x134 / 4] = reinterpret_cast<Word>(image + 0x66550);
    scene[0] = reinterpret_cast<Word>(scene_table);
    scene[0x0c / 4] = s.joint;
    scene[0x11c / 4] = s.dirty;
    f.set_links(s.parent, s.count ? reinterpret_cast<Word>(f.first_list) : 0, s.count);
    *f.guard = s.guard;

    Matrix request{};
    for (Word i = 0; i < 16; ++i) {
        const Word local = i == 15 ? 0 : i == 7 ? 0x7fc12345 : 0x3f800000 + i;
        const Word world = 0x40000000 + i;
        scene[0x1c / 4 + i] = local;
        scene[0x5c / 4 + i] = world;
        switch (s.request) {
        case Request::other: request[i] = 0x41000000 + i; break;
        case Request::local: request[i] = local; break;
        case Request::world: request[i] = world; break;
        case Request::signed_zero: request[i] = i == 15 ? 0x80000000 : local; break;
        }
    }

    const Word eax = reinterpret_cast<SetMatrix>(scene_table[0x1c / 4])(scene, s.selector, request.data());
    std::printf("%s selector=%08x eax=%08x guard=%08x dirty=%08x parent=%08x list=%08x count=%08x joint=%08x",
                s.name, s.selector, eax, Word(*f.guard), scene[0x11c / 4], f.identity(scene[0x08 / 4]),
                f.list_identity(), scene[0x14 / 4], scene[0x0c / 4]);
    print_matrix("local", scene + 0x1c / 4);
    print_matrix("world", scene + 0x5c / 4);
    std::printf(" events=");
    for (size_t i = 0; i < f.event_count; ++i) {
        const auto e = f.events[i];
        std::printf("%s%c.%x", i ? "," : "", e.kind, e.receiver);
        if (e.kind == 'n') std::printf(".%x", e.source);
        if (e.kind != 'd') std::printf(".%x", e.code);
    }
    std::printf(" checkpoints=");
    for (size_t i = 0; i < f.event_count; ++i) {
        const auto e = f.events[i];
        std::printf("%s%08x.%08x.%08x.%08x", i ? "," : "", e.dirty, e.guard, e.local_first, e.local_last);
    }
    std::puts("");
    active = nullptr;
}

int wmain(int argc, wchar_t** argv) {
    static_assert(sizeof(void*) == 4, "x86 only");
    if (argc != 2) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::terrain));
    if (!image) return 2;
    const auto* original_table = reinterpret_cast<void* const*>(image + 0x66558);
    if (original_table[0] != image + 0x4fe40 || original_table[0x1c / 4] != image + 0x54c70 ||
        original_table[0x30 / 4] != image + 0x55280) return 3;
    using R = Request;
    using B = Behavior;
    constexpr Word no_joint = 0xffffffff;
    const Scenario scenarios[] = {
        {"local_equal_0", 0, 0, no_joint, 3, 2, 0xa4, R::local, B::plain},
        {"local_equal_1", 1, 0, 7, 3, 2, 0xa4, R::local, B::plain},
        {"world_equal_2", 2, 0, 7, 3, 2, 0xa4, R::world, B::plain},
        {"signed_zero", 0, 0, no_joint, 0, 0, 0xa4, R::signed_zero, B::plain},
        {"dirty_equal", 0, 8, no_joint, 3, 0, 0xa5, R::local, B::plain},
        {"local_write_1", 1, 0, 7, 3, 2, 0xa5, R::other, B::plain},
        {"world_write_2", 2, 0, 7, 0, 0, 0xa5, R::other, B::plain},
        {"world_detach_2", 2, 0, 7, 3, 0, 0xa5, R::other, B::detach},
        {"joint_cleared_0", 0, 9, 7, 3, 0, 0xa5, R::other, B::clear_joint},
        {"negative_count", 0, 0, no_joint, 0, 0x80000001, 0xa5, R::other, B::plain},
        {"query_sets_dirty", 0, 0, no_joint, 3, 2, 0xa5, R::other, B::make_dirty},
        {"query_clears_dirty", 0, 9, no_joint, 3, 0, 0xa5, R::local, B::make_clean},
        {"callback_reloads", 0, 0, no_joint, 3, 1, 0xa5, R::other, B::change_links},
    };
    std::puts("# Terrain+54c70 normalized scene tokens; q=query, n=notify, d=invalidate");
    std::puts("# Checkpoint words at each callback: dirty.guard.local[0].local[15]");
    for (const auto& s : scenarios) run(s, image);
    return 0;
}
