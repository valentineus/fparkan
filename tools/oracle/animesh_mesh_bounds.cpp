// AniMesh.dll RVA 0x9510, with live callback and x87 snapshots.
// Build x86 with /std:c++20 /EHsc /W4 /WX /Od /MT /arch:IA32.
// argv[1] is the GOG AniMesh.dll. Each line describes one independent case.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cstdlib>

using Word = std::uint32_t;
using Byte = unsigned char;
static_assert(sizeof(void*) == 4);
constexpr unsigned mesh_size = 0x300, node_size = 0x130, part_size = 0x78;
struct Event { std::array<Word, 8> words; };
static std::array<Event, 64> events;
static unsigned event_count, phase_count, test_case;
static Byte* current_mesh;
static Word* support;
static Word* query_peer;
static Word* scene;

static Word read(const Byte* bytes, unsigned offset) {
    Word result;
    std::memcpy(&result, bytes + offset, sizeof(result));
    return result;
}
static void write(Byte* bytes, unsigned offset, Word value) {
    std::memcpy(bytes + offset, &value, sizeof(value));
}
static constexpr unsigned case_count = 32;
static constexpr unsigned scenarios[]{0, 1, 3, 4, 6, 9, 12, 15};
static unsigned scenario(unsigned test) {
    return test < 24 ? test : scenarios[test - 24];
}
static void initial_fp(Byte* image, unsigned live) {
    std::memset(image, 0, 108);
    write(image, 0, 0x007f);
    write(image, 4, ((8u - live) & 7u) << 11);
    write(image, 8, 0xffffu >> (2 * live));
    for (unsigned i = 0; i < live; ++i) {
        const std::uint64_t significand = 0x8000000000000000ull | (std::uint64_t(i) << 50);
        const std::uint16_t exponent = static_cast<std::uint16_t>(0x3fff + i);
        std::memcpy(image + 28 + i * 10, &significand, 8);
        std::memcpy(image + 36 + i * 10, &exponent, 2);
    }
}
static void record(Word kind, Word a = 0, Word b = 0, Word c = 0, const Word* flags = nullptr) {
    if (event_count == events.size()) std::abort();
    auto& words = events[event_count++].words;
    words = {kind, a, b, c, 0, 0, 0, 0};
    if (flags) std::memcpy(words.data() + 4, flags, 16);
}
static Word __fastcall query(void* mesh, Word iid, void** output) {
    if (iid != 0x17 || mesh != query_peer) std::abort();
    record(1, iid);
    const bool present = test_case == 4 || test_case == 5 || test_case == 6 ||
                         test_case == 11 || test_case == 12 || test_case == 17 ||
                         test_case == 20;
    *output = present ? static_cast<void*>(support) : nullptr;
    return present ? 1u : 0u;
}
static void __stdcall support_sphere(void* self, Word mode, Word* output) {
    if (self != support || mode != 0) std::abort();
    record(2, mode);
    if (test_case == 5) write(current_mesh, 0x114, 0x42c80000);
    if (test_case == 17) {
        write(current_mesh, 0x4c, 0);
        current_mesh[0x202] = 0;
    }
    constexpr Word value[]{0x41a00000, 0xc1800000, 0x41200000, 0x3f800000};
    std::memcpy(output, value, sizeof(value));
}
static Word __fastcall geometry_state(void* self, void*) {
    if (self != scene) std::abort();
    const Word state = 0x1200u + phase_count++;
    record(3, state);
    if (test_case == 16 && state == 0x1200) {
        write(current_mesh, 0x124, 0x41000000);
        write(current_mesh, 0x130, 0x40400000);
    }
    return state;
}
static void __fastcall geometry_sphere(void* self, const Word* descriptor, Word selector,
                                       Word* out, const Word* flags) {
    if (static_cast<Byte*>(self) != current_mesh + 8 || selector || descriptor[1] > 1) std::abort();
    record(4, descriptor[0], descriptor[1], selector, flags);
    std::array<Word, 4> value = descriptor[1]
        ? std::array<Word, 4>{0x40a00000, 0x40400000, 0x41000000, 0x40800000}
        : std::array<Word, 4>{0x3f800000, 0x40000000, 0x40400000, 0x40000000};
    if (test_case == 13) value[3] = 0;
    if (test_case == 14) value[3] = descriptor[1] ? 0xc0800000 : 0xc0000000;
    std::memcpy(out, value.data(), 16);
}
static void __fastcall geometry_corners(void* self, const Word* descriptor, Word selector,
                                        Word* out, const Word* flags) {
    if (static_cast<Byte*>(self) != current_mesh + 8 || selector || descriptor[1] > 1) std::abort();
    record(5, descriptor[0], descriptor[1], selector, flags);
    const Word lo = descriptor[1] ? 0xc0400000 : 0xc0000000;
    const Word hi = descriptor[1] ? 0x40e00000 : 0x40800000;
    for (unsigned i = 0; i < 24; ++i) out[i] = (i & 1) ? hi : lo;
    if (test_case == 15 && descriptor[1] == 0) {
        write(current_mesh, 0x1ac, 1);
        write(current_mesh, 0x124, 0x41200000);
        write(current_mesh, 0x130, 0x40000000);
    }
}
static void run(HMODULE module, unsigned case_id) {
    const unsigned test = scenario(case_id);
    auto* base = reinterpret_cast<Byte*>(module);
    Word mesh_table[]{reinterpret_cast<Word>(&query)};
    Word query_record[]{reinterpret_cast<Word>(mesh_table)};
    query_peer = query_record;
    Word support_table[0x40 / 4]{};
    support_table[0x3c / 4] = reinterpret_cast<Word>(&support_sphere);
    Word scene_table[0x28 / 4]{};
    scene_table[0x24 / 4] = reinterpret_cast<Word>(&geometry_state);
    Word mesh_node_table[0x14 / 4]{};
    mesh_node_table[0xc / 4] = reinterpret_cast<Word>(&geometry_sphere);
    mesh_node_table[0x10 / 4] = reinterpret_cast<Word>(&geometry_corners);
    Word support_record[]{reinterpret_cast<Word>(support_table)};
    Word scene_record[]{reinterpret_cast<Word>(scene_table)};
    support = support_record;
    scene = scene_record;
    alignas(4) std::array<Byte, mesh_size> mesh{};
    alignas(4) std::array<Byte, 2 * part_size> parts{};
    alignas(16) std::array<Byte, 2 * node_size> nodes{};
    constexpr Word corners[]{
        0xbf800000,0xc0000000,0xc0400000, 0x40800000,0xc0000000,0xc0400000,
        0x40800000,0x40a00000,0xc0400000, 0xbf800000,0x40a00000,0xc0400000,
        0xbf800000,0x40a00000,0x40c00000, 0xbf800000,0xc0000000,0x40c00000,
        0x40800000,0xc0000000,0x40c00000, 0x40800000,0x40a00000,0x40c00000,
        0x3f800000,0x40000000,0x40400000,0x40800000,0xffffffff,0
    };
    std::memcpy(parts.data(), corners, sizeof(corners));
    std::memcpy(parts.data() + part_size, corners, sizeof(corners));
    write(parts.data() + part_size, 0x70, 1);
    write(parts.data() + part_size, 0x74, 7);
    if (test >= 8 && test <= 10) {
        const unsigned axis = test == 9 ? 1 : 0;
        const auto old_max = corners[21 + axis];
        for (unsigned row = 0; row < 8; ++row) {
            const auto value = corners[row * 3 + axis] == old_max
                ? (test == 10 ? 0x40c00000u : 0x41400000u)
                : (test == 10 ? 0xc0400000u : 0xc1200000u);
            write(parts.data(), row * 12 + axis * 4, value);
        }
    }
    if (test == 13 || test == 14) {
        write(parts.data(), 0x6c, test == 13 ? 0 : 0xc0000000);
        write(parts.data() + part_size, 0x6c, test == 13 ? 0 : 0xc0800000);
    }
    if (test == 18) {
        write(parts.data(), 0, 0x7f812345);
        write(parts.data(), 21 * 4, 0x80000000);
    }
    if (test == 19) write(parts.data(), 0x6c, 0x7fc12345);
    if (test == 21) {
        write(parts.data(), 0x70, 0);
        write(parts.data() + part_size, 0x70, 0xffffffff);
    }
    if (test == 22) {
        write(parts.data(), 0x6c, 1);
        write(parts.data() + part_size, 0x6c, 0x80000001);
    }
    constexpr Word parent[]{0x3f800000,0,0,0x41200000, 0,0x3f800000,0,0x41a00000,
                            0,0,0x3f800000,0x41f00000, 0,0,0,0x3f800000};
    constexpr Word child[]{0,0xbf800000,0,0x447a0000, 0x3f800000,0,0,0x447a0000,
                           0,0,0x3f800000,0x447a0000, 0,0,0,0x3f800000};
    std::memcpy(nodes.data() + 0x60, parent, sizeof(parent));
    std::memcpy(nodes.data() + node_size + 0x60, child, sizeof(child));
    write(nodes.data(), 0x18, 0xffffffff);
    write(nodes.data() + node_size, 0x18, 0);
    unsigned short flags[]{0, static_cast<unsigned short>(test == 5 ? 1 : 0)};
    Word res0[]{reinterpret_cast<Word>(&flags[0])}, res1[]{reinterpret_cast<Word>(&flags[1])};
    write(nodes.data(), 0x12c, reinterpret_cast<Word>(res0));
    write(nodes.data() + node_size, 0x12c, reinterpret_cast<Word>(res1));
    std::memset(mesh.data() + 0x54, 0xa5, 0xfc);
    current_mesh = mesh.data();
    write(mesh.data(), 0, reinterpret_cast<Word>(base + 0x2057c));
    write(mesh.data(), 0x18, reinterpret_cast<Word>(query_peer));
    write(mesh.data(), 8, reinterpret_cast<Word>(mesh_node_table));
    write(mesh.data(), 0x1c, reinterpret_cast<Word>(scene));
    write(mesh.data(), 0x48, reinterpret_cast<Word>(parts.data()));
    const bool two = (test >= 3 && test <= 6) || (test >= 11 && test != 20);
    write(mesh.data(), 0x4c, test == 7 || test == 20 ? 0 : two ? 2 : 1);
    write(mesh.data(), 0x1a8, reinterpret_cast<Word>(nodes.data()));
    write(mesh.data(), 0x1ac, two ? 2 : 0);
    mesh[0x154] = (test == 2 || test == 6 || test == 11 || test == 12 || test == 23) ? 1 : 0;
    write(mesh.data(), 0x158, test == 6 ? 0x80000000 : test == 11 ? 0xc0000000 :
          test == 12 ? 0x7fc12345 : test == 23 ? 0x7f812345 : 0x40000000);
    write(mesh.data(), 0x15c, test == 6 ? 0 : test == 11 ? 0xc0400000 : 0x40400000);
    write(mesh.data(), 0x160, test == 6 ? 0 : test == 11 ? 0xc0800000 : 0x40800000);
    mesh[0x202] = test == 0 ? 0 : 1;
    event_count = phase_count = 0;
    using Prepass = void (__thiscall*)(void*);
    const auto prepass = reinterpret_cast<Prepass>(base + 0x9510);
    alignas(16) Byte host[512], fp[108], initial[108];
    initial_fp(initial, case_id < 24 ? 0 : 1 + ((case_id - 24) % 3));
    const Word mxcsr = 0x1f80;
    __asm {
        fxsave host
        frstor initial
        ldmxcsr mxcsr
    }
    prepass(mesh.data());
    Word final_mxcsr;
    __asm {
        stmxcsr final_mxcsr
        fnsave fp
        fxrstor host
    }
    std::printf("%u %04x %04x %04x %08x %02x %u", case_id, read(fp, 0) & 0xffff,
                read(fp, 4) & 0xffff, read(fp, 8) & 0xffff, final_mxcsr,
                unsigned(mesh[0x202]), event_count);
    for (unsigned off = 0x54; off < 0x150; off += 4) std::printf(" %08x", read(mesh.data(), off));
    for (unsigned i = 0; i < event_count; ++i)
        for (Word word : events[i].words) std::printf(" %08x", word);
    for (unsigned i = 28; i < 108; ++i) std::printf(" %02x", unsigned(fp[i]));
    std::printf("\n");
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const auto image = load_gog_animesh_image(argv[1]);
    if (!image) return 2;
    for (unsigned test = 0; test < case_count; ++test) {
        test_case = scenario(test);
        run(image, test);
    }
    return 0;
}
