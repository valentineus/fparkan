// Execute AniMesh.dll +0x2ff0 and its +0x3ed0/+0x4990 dependencies.
// External factories, virtual calls and allocation are controlled by this fixture.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>
#include <initializer_list>

using Word = std::uint32_t;
constexpr unsigned words = 0x7bc / 4, block_words = 256, max_blocks = 16, max_events = 128;
constexpr Word owner_id = 0x60000000, parent_id = 0x61000000, resource_id = 0x62000000,
    entry_id = 0x40000000, file_id = 0x50000000, name_id = 0x50000100,
    block_id = 0x30000000, object_id = 0x70000000;
enum ObjectId : Word { Resource = 1, Parent, Class, Mesh, Control, Queue, Collision,
    Sound, Effects, Wizard, Behaviour, Hallway, Men, CollisionManager, ControlInterface,
    BehaviourInterface };
struct Request {
    Word magic, previous_kind, parent, parent_query, parent_kind, queue, sound, fail_helper,
        control_query, control_count, behaviour_query, behaviour_count, seed, file_length,
        name_length, name_count, preallocate, mutate_kind;
};
struct Reply {
    Word result, event_count, events[max_events][12], scene[words], block_count;
    Word blocks[max_blocks][block_words];
};
struct Object { void** table; Word id; };
static_assert(sizeof(Request) == 18 * 4);
static_assert(sizeof(Reply) == (2 + max_events * 12 + words + 1 + max_blocks * block_words) * 4);

static Request input;
static Reply output;
static BYTE* image;
static Word scene[words], blocks[max_blocks][block_words], block_kind[max_blocks], block_count;
static Word headers[64], entry[0x1c0 / 4];
static char file_text[40], name_text[40];
static BYTE frame_seed[0xa8];
static bool identity_mode, constructing_scene;
static Word constructor_children[10];
static Object objects[17];
static void* generic_table[13], *resource_table[13], *parent_table[13], *class_table[13],
    *queue_table[13], *sound_table[13], *interface_table[13];
static bool valid;

static Word addr(const void* p) { return reinterpret_cast<Word>(p); }
static Word oid(ObjectId id) { return object_id + static_cast<Word>(id) * 4; }
static Word object_address(Word p) {
    if (p == addr(scene)) return owner_id;
    if (p == addr(file_text)) return file_id;
    if (p == addr(name_text)) return name_id;
    if (p == addr(entry)) return entry_id;
    if (p >= addr(entry) && p < addr(entry) + sizeof(entry)) return entry_id + p - addr(entry);
    for (Word i = 1; i < 17; ++i) if (p == addr(&objects[i])) return oid(static_cast<ObjectId>(i));
    for (Word i = 0; i < block_count; ++i)
        if (p == addr(blocks[i])) return block_id + i * 0x1000;
    for (const Word rva : {0x202f8u, 0x20324u, 0x20328u, 0x256e4u})
        if (p == addr(image + rva)) return 0x10000000 + rva;
    return p;
}
static void event(Word kind, std::initializer_list<Word> args, Word eax = 0, Word value = 0) {
    if (output.event_count == max_events || args.size() > 9) { valid = false; return; }
    Word* e = output.events[output.event_count++];
    e[0] = kind; unsigned i = 1; for (const Word arg : args) e[i++] = arg;
    e[10] = eax; e[11] = value;
}
static Word __stdcall open_resource(const char* file, Word mode) {
    event(1, {object_address(addr(file)), mode}, oid(Resource));
    return addr(&objects[Resource]);
}
static Word __stdcall resource_index(Object* self, const char* name) {
    valid &= self == &objects[Resource];
    event(2, {oid(Resource), object_address(addr(name))}, 1); return 1;
}
static Word __stdcall resource_entry(Object* self, Word index, Word zero) {
    valid &= self == &objects[Resource] && index == 1 && zero == 0;
    event(3, {oid(Resource), index, zero}, entry_id); return addr(entry);
}
static Word __stdcall resource_base(Object* self) {
    valid &= self == &objects[Resource];
    event(4, {oid(Resource)}, 0x41000000); return addr(headers);
}
static Word __fastcall parent_query(Object* self, Word selector, Word* out) {
    valid &= self == &objects[Parent] && selector == 6;
    if (input.parent_query) *out = addr(&objects[Class]);
    event(5, {oid(Parent), selector}, input.parent_query, input.parent_query ? oid(Class) : 0);
    return input.parent_query;
}
static Word __fastcall class_kind(Object* self, void*) {
    valid &= self == &objects[Class];
    event(6, {oid(Class)}, input.parent_kind); return input.parent_kind;
}
static Word __fastcall assign(Object* self, Word selector, Word* destination) {
    if (selector == 7) {
        const Word result = self->id == Control ? input.control_query : input.behaviour_query;
        const ObjectId iface = self->id == Control ? ControlInterface : BehaviourInterface;
        if (result) *destination = addr(&objects[iface]);
        event(20, {oid(static_cast<ObjectId>(self->id)), selector}, result, result ? oid(iface) : 0);
        return result;
    }
    const Word offset = addr(destination) - addr(scene);
    valid &= offset < sizeof(scene) && !(offset & 3);
    event(8, {oid(static_cast<ObjectId>(self->id)), selector, offset});
    *destination = oid(static_cast<ObjectId>(self->id)) ^ selector;
    if (self->id == Effects && selector == 0x13 && input.mutate_kind != 0xffffffff)
        scene[0x6d8 / 4] = input.mutate_kind;
    return 0;
}
static Word __stdcall behaviour_count(Object* self) {
    valid &= self == &objects[ControlInterface] || self == &objects[BehaviourInterface];
    const Word count = self == &objects[ControlInterface] ? input.control_count : input.behaviour_count;
    event(21, {oid(static_cast<ObjectId>(self->id))}, count); return count;
}
static Word __stdcall queue_enabled(Object* self) {
    valid &= self == &objects[Queue]; event(11, {oid(Queue)}, input.queue); return input.queue;
}
static Word __fastcall release_object(Object* self, void*) {
    event(15, {oid(static_cast<ObjectId>(self->id))});
    if (self->id == Resource) scene[0x13c / 4] ^= 0x1234;
    return 0;
}
static Word __stdcall create_sound(Object* self, Word a, Word b, Word owner) {
    valid &= self == &objects[Sound];
    event(14, {oid(Sound), a, b, object_address(owner)}, oid(Sound)); return oid(Sound);
}
static Object* __stdcall load_mesh(Word a, Word b, Word owner) {
    event(7, {object_address(a), object_address(b), object_address(owner)}, oid(Mesh));
    return &objects[Mesh];
}
static Word __stdcall load_material(Word a, Word b, Word owner) {
    event(9, {object_address(a), object_address(b), object_address(owner)}, 0x71000000);
    return 0x71000000;
}
static Word __stdcall create_light(Word a, Word b, Word owner) {
    event(10, {a, b, object_address(owner)}, 0x71000004); return 0x71000004;
}
static Object* __stdcall load_control(Word a, Word b, Word c, Word d, Word e, Word f,
                                      Word owner, Word kind) {
    event(12, {object_address(a), object_address(b), object_address(c), object_address(d),
        object_address(e), object_address(f), object_address(owner), kind}, oid(Control));
    return &objects[Control];
}
static Object* __stdcall get_queue() { event(13, {}, oid(Queue)); return &objects[Queue]; }
static Object* __stdcall collision_object(Word owner, Word kind) {
    event(16, {object_address(owner), kind}, oid(Collision)); return &objects[Collision];
}
static Object* __stdcall get_sound() {
    const Word result = input.sound ? oid(Sound) : 0;
    event(17, {}, result); return input.sound ? &objects[Sound] : nullptr;
}
static Object* __stdcall create_effects(Word a, Word b, Word owner) {
    event(18, {a, b, object_address(owner)}, oid(Effects)); return &objects[Effects];
}
static Object* __stdcall create_wizard(Word a, Word b, Word owner) {
    event(19, {a, b, object_address(owner)}, oid(Wizard)); return &objects[Wizard];
}
static Object* __stdcall create_behaviour(Word a, Word b, Word owner) {
    event(22, {object_address(a), object_address(b), object_address(owner)}, oid(Behaviour));
    return &objects[Behaviour];
}
static Object* __stdcall create_hallway(Word a, Word b, Word owner) {
    event(23, {object_address(a), object_address(b), object_address(owner)}, oid(Hallway));
    return &objects[Hallway];
}
static Object* __stdcall create_men(Word a, Word b, Word owner) {
    event(24, {object_address(a), object_address(b), object_address(owner)}, oid(Men));
    return &objects[Men];
}
static Object* __stdcall collision_manager(Word owner) {
    event(25, {object_address(owner)}, oid(CollisionManager)); return &objects[CollisionManager];
}
static void fill_block(Word i) {
    auto* bytes = reinterpret_cast<BYTE*>(blocks[i]);
    for (Word j = 0; j < sizeof(blocks[i]); ++j)
        bytes[j] = static_cast<BYTE>((input.seed + i * 0x13579u + j * 73) ^ (j >> 3));
}
static void* __cdecl allocate(Word size) {
    if (constructing_scene && size == sizeof(constructor_children)) return constructor_children;
    if (block_count >= max_blocks || size > sizeof(blocks[0]) || (size == 0x24 && input.fail_helper)) {
        event(26, {size}); return nullptr;
    }
    const Word i = block_count++;
    fill_block(i);
    block_kind[i] = size == 0x24 ? 1 : size % 0x4c == 0 ? 2 : 3;
    event(26, {size}, block_id + i * 0x1000);
    return blocks[i];
}
static void __cdecl free_block(void* p) { event(27, {object_address(addr(p))}); }
static bool patch_call(Word at, Word expected, const void* replacement) {
    BYTE* p = image + at; Word rel; std::memcpy(&rel, p + 1, 4);
    if (p[0] != 0xe8 || addr(p + 5) + rel != addr(image + expected)) return false;
    DWORD protection, ignored;
    if (!VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    rel = addr(replacement) - addr(p + 5); std::memcpy(p + 1, &rel, 4);
    FlushInstructionCache(GetCurrentProcess(), p, 5);
    return VirtualProtect(p, 5, protection, &ignored) != 0;
}
static bool patch_jump(Word at, const void* replacement) {
    BYTE* p = image + at; DWORD protection, ignored;
    if (!VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection)) return false;
    const Word rel = addr(replacement) - addr(p + 5); p[0] = 0xe9; std::memcpy(p + 1, &rel, 4);
    FlushInstructionCache(GetCurrentProcess(), p, 5);
    return VirtualProtect(p, 5, protection, &ignored) != 0;
}

static bool run() {
    if (input.file_length > 39 && input.file_length != 0xffffffff) return false;
    if (input.name_length > 39 && input.name_length != 0xffffffff) return false;
    if (input.name_count > 2 || input.control_count > 3 || input.behaviour_count > 3) return false;
    std::memset(&output, 0, sizeof(output)); std::memset(block_kind, 0, sizeof(block_kind));
    for (Word i = 0; i < words; ++i) scene[i] = (input.seed + i * 73) ^ (i >> 3);
    if (identity_mode) {
        using Construct = Word (__thiscall*)(Word*, Word, Word);
        constructing_scene = true;
        const Word result = reinterpret_cast<Construct>(image + 0x1000)(scene, 0, 0);
        constructing_scene = false;
        if (result != addr(scene)) return false;
    }
    for (Word i = 0; i < sizeof(frame_seed); ++i) frame_seed[i] = static_cast<BYTE>((input.seed + i * 73) ^ (i >> 3));
    for (Word i = 0; i < 40; ++i) {
        file_text[i] = i == input.file_length ? 0 : static_cast<char>('a' + i % 26);
        name_text[i] = i == input.name_length ? 0 : static_cast<char>('A' + i % 26);
    }
    headers[16] = input.magic;
    scene[1] = input.parent ? addr(&objects[Parent]) : 0;
    scene[0x6d8 / 4] = input.previous_kind; scene[0x6f4 / 4] = 0;
    scene[0x6e8 / 4] = input.name_count;
    scene[0x6ec / 4] = input.preallocate ? input.name_count + 2 : input.name_count ? input.name_count + 1 : 0;
    block_count = 0;
    if (scene[0x6ec / 4]) { fill_block(0); block_kind[0] = 2; block_count = 1; }
    scene[0x6e4 / 4] = block_count ? addr(blocks[0]) : 0;
    valid = true;
    Word result, self = addr(scene), file = input.file_length == 0xffffffff ? 0 : addr(file_text),
        name = input.name_length == 0xffffffff ? 0 : addr(name_text), entry_point = addr(image + 0x2ff0);
    __asm {
        cld
        mov esi, offset frame_seed
        lea edi, [esp - 0xb4]
        mov ecx, 0xa8
        rep movsb
        push name
        push file
        mov ecx, self
        call dword ptr [entry_point]
        mov result, eax
    }
    if (!valid) return false;
    output.result = result; output.block_count = block_count;
    std::memcpy(output.scene, scene, sizeof(scene));
    output.scene[1] = object_address(output.scene[1]);
    output.scene[0x6e4 / 4] = object_address(output.scene[0x6e4 / 4]);
    output.scene[0x6f4 / 4] = object_address(output.scene[0x6f4 / 4]);
    output.scene[0x1b4 / 4] = object_address(output.scene[0x1b4 / 4]);
    for (Word i = 0; i < block_count; ++i) {
        std::memcpy(output.blocks[i], blocks[i], sizeof(blocks[i]));
        if (block_kind[i] == 1) {
            for (Word j : {0u, 1u, 2u, 5u, 6u}) output.blocks[i][j] = object_address(output.blocks[i][j]);
        } else if (block_kind[i] == 3) {
            for (Word j = 0; j < block_words; ++j)
                for (const ObjectId iface : {ControlInterface, BehaviourInterface})
                    if (output.blocks[i][j] == addr(&objects[iface])) output.blocks[i][j] = oid(iface);
        }
    }
    return true;
}

// Exercise the real constructor, loader and both DLLs on the same scene.
// The resource and allocation boundaries remain the controlled fixture above.
static bool run_identity(HMODULE terrain, bool binary) {
    identity_mode = true;
    input = {0x554c5442, 0, 0, 1, 3, 1, 1, 0, 1, 2, 1, 2, 17, 5, 6, 0, 0, 0xffffffff};
    if (!run() || output.result != 1) return false;
    identity_mode = false;
    using Query = Word (__fastcall*)(Word*, Word, Word*);
    Word primary = 0xaaaaaaaa;
    const Word found = reinterpret_cast<Query>(image + 0x12d0)(scene + 0x130 / 4, 6, &primary);
    if (found != 1 || primary != addr(scene) || scene[0x1b0 / 4] != primary) return false;
    const auto* table = reinterpret_cast<const Word*>(scene[0]);
    if (scene[0] != addr(image + 0x201d4) || table[0x24 / 4] != addr(image + 0x17d60)) return false;
    std::array<Word, 16> building{};
    building[0x30 / 4] = primary;
    std::array<Word, words> expected;
    std::memcpy(expected.data(), scene, sizeof(scene));
    using Set = Word (__stdcall*)(Word*, Word);
    using Identity = Word (__fastcall*)(Word*, Word);
    const auto set = reinterpret_cast<Set>(image + 0x17d70);
    const auto identity = reinterpret_cast<Identity>(reinterpret_cast<BYTE*>(terrain) + 0x33540);
    const auto query = [&](Word value) {
        if (set(scene, value) != addr(scene)) return false;
        expected[0x120 / 4] = value;
        const Word result = identity(building.data(), 0x12345678);
        if (result != value || std::memcmp(expected.data(), scene, sizeof(scene))) return false;
        if (binary) {
            const std::array<Word, 4> reply = {output.result, found, owner_id, result};
            return std::fwrite(reply.data(), sizeof(reply), 1, stdout) == 1;
        }
        std::printf("I %08x %08x %08x %08x\n", output.result, found, owner_id, result);
        return true;
    };
    if (binary) {
        for (;;) {
            Word value;
            const size_t n = std::fread(&value, 1, sizeof(value), stdin);
            if (!n && std::feof(stdin)) return true;
            if (n != sizeof(value) || !query(value)) return false;
        }
    }
    for (const Word value : {0u, 1u, 0x80000000u, 0x7fc12345u, 0xffffffffu})
        if (!query(value)) return false;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 2 && (argc != 4 || (std::wcscmp(argv[2], L"--identity") &&
                                      std::wcscmp(argv[2], L"--identity-stdio")))) ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e};
    HMODULE module = map_gog_image(argv[1], 172032, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    reinterpret_cast<void (__cdecl*)()>(image + 0x2cd0)();
    for (Word i = 1; i < 17; ++i) { objects[i].id = i; objects[i].table = generic_table; }
    generic_table[0] = reinterpret_cast<void*>(&assign);
    resource_table[1] = reinterpret_cast<void*>(&release_object);
    resource_table[3] = reinterpret_cast<void*>(&resource_index);
    resource_table[5] = reinterpret_cast<void*>(&resource_base);
    resource_table[6] = reinterpret_cast<void*>(&resource_entry);
    parent_table[0] = reinterpret_cast<void*>(&parent_query);
    class_table[11] = reinterpret_cast<void*>(&class_kind);
    queue_table[12] = reinterpret_cast<void*>(&queue_enabled);
    sound_table[1] = reinterpret_cast<void*>(&release_object);
    sound_table[4] = reinterpret_cast<void*>(&create_sound);
    interface_table[9] = reinterpret_cast<void*>(&behaviour_count);
    objects[Resource].table = resource_table; objects[Parent].table = parent_table;
    objects[Class].table = class_table; objects[Queue].table = queue_table;
    objects[Sound].table = sound_table; objects[ControlInterface].table = interface_table;
    objects[BehaviourInterface].table = interface_table;
    const struct { Word at, target; const void* replacement; } patches[] = {
        {0x3006,0x19318,reinterpret_cast<void*>(&open_resource)},
        {0x3228,0x16a70,reinterpret_cast<void*>(&load_mesh)},
        {0x329a,0x192fa,reinterpret_cast<void*>(&load_material)},
        {0x32aa,0x19330,reinterpret_cast<void*>(&create_light)},
        {0x32e7,0x1934e,reinterpret_cast<void*>(&load_control)},
        {0x3360,0x192f4,reinterpret_cast<void*>(&get_queue)},
        {0x337b,0x19348,reinterpret_cast<void*>(&collision_object)},
        {0x3392,0x19312,reinterpret_cast<void*>(&get_sound)},
        {0x33ba,0x192e2,reinterpret_cast<void*>(&create_effects)},
        {0x33ec,0x192dc,reinterpret_cast<void*>(&create_wizard)},
        {0x348d,0x192dc,reinterpret_cast<void*>(&create_wizard)},
        {0x3426,0x192d0,reinterpret_cast<void*>(&create_behaviour)},
        {0x34bd,0x192d0,reinterpret_cast<void*>(&create_behaviour)},
        {0x3470,0x192ee,reinterpret_cast<void*>(&create_men)},
        {0x3520,0x192ee,reinterpret_cast<void*>(&create_men)},
        {0x34fe,0x192d6,reinterpret_cast<void*>(&create_hallway)},
        {0x3538,0x19342,reinterpret_cast<void*>(&collision_manager)},
    };
    for (const auto& p : patches) if (!patch_call(p.at, p.target, p.replacement)) return 4;
    if (image[0x19466] != 0x6a || image[0x1935d] != 0xff ||
        !patch_jump(0x19466, reinterpret_cast<void*>(&allocate)) ||
        !patch_jump(0x1935d, reinterpret_cast<void*>(&free_block))) return 4;
    if (argc == 4) {
        constexpr std::array<BYTE, 32> terrain_sha = {
            0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,0x96,
            0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad};
        const HMODULE terrain = map_gog_image(argv[3], 499712, terrain_sha);
        if (!terrain) return 3;
        const bool ok = run_identity(terrain, !std::wcscmp(argv[2], L"--identity-stdio"));
        FreeLibrary(terrain);
        FreeLibrary(module);
        return ok && !std::fflush(stdout) ? 0 : 5;
    }
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run() ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(module); return std::fflush(stdout) ? 6 : 0;
}
