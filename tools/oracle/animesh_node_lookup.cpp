// x86 oracle for AniMesh 0x12530/0x5b40 and Terrain 0x33540.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word at(HMODULE module, Word rva) { return ptr(module) + rva; }
static void check(bool ok, int line) {
    if (ok) return;
    std::fprintf(stderr, "check at line %d\n", line);
    std::abort();
}
#define CHECK(x) check((x), __LINE__)
static std::array<Word, 0x220 / 4> mesh;
static std::array<Word, 4 * 0x130 / 4> nodes;
static std::array<Word, 3 * 0x44 / 4> records;
static std::array<Word, 9> owner;
static std::array<BYTE, 256> stream;
static std::array<BYTE, 64> list;
static std::array<Word, 2> pair;
static Word* shared_result;
static std::array<Word, 16> building, identity, identity_table;
static Word seen_eax, seen_ecx, seen_edx, current_index, refresh_count;

static void put16(BYTE* dst, std::uint16_t value) { std::memcpy(dst, &value, 2); }
static void put32(BYTE* dst, Word value) { std::memcpy(dst, &value, 4); }
static constexpr std::array<Word, 12> float_bits = {
    0, 0x80000000, 1, 0x80000001, 0x3f800000, 0xbf800000,
    0x7f800000, 0xff800000, 0x7fc12345, 0x7f812345, 0x7f7fffff, 0x00800000
};
static void __fastcall refresh_callback(Word* self) {
    CHECK(self == mesh.data() && current_index < 4);
    CHECK(shared_result[9] == 0xa5a5a5a5 && shared_result[10] == 0xa5a5a5a5 &&
          shared_result[11] == 0xa5a5a5a5);
    ++refresh_count;
    Word* node = nodes.data() + current_index * 0x130 / 4;
    node[8 / 4] = (node[8 / 4] + 1) % 4;
}
static void patch_refresh(HMODULE ani, const void* replacement, Word& saved) {
    BYTE* site = reinterpret_cast<BYTE*>(at(ani, 0x5c3d));
    Word rel; std::memcpy(&rel, site + 1, 4);
    CHECK(site[0] == 0xe8);
    if (replacement) {
        CHECK(ptr(site + 5) + rel == at(ani, 0x8b30));
        saved = rel;
        rel = ptr(replacement) - ptr(site + 5);
    } else {
        rel = saved;
    }
    DWORD protection, ignored;
    CHECK(VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &protection));
    std::memcpy(site + 1, &rel, 4);
    CHECK(FlushInstructionCache(GetCurrentProcess(), site, 5));
    CHECK(VirtualProtect(site, 5, protection, &ignored));
}
static Word normalize(Word value) {
    if (value >= ptr(nodes.data()) && value < ptr(nodes.data()) + sizeof(nodes))
        return 0x5000 + value - ptr(nodes.data());
    if (value >= ptr(list.data()) && value < ptr(list.data()) + list.size())
        return 0x7000 + value - ptr(list.data());
    return value;
}
// Record the registers at the tail-jump boundary before a compiler prologue.
__declspec(naked) static Word identity_callback() {
    __asm {
        mov seen_eax, eax
        mov seen_ecx, ecx
        mov seen_edx, edx
        mov eax, 0x80000001
        ret
    }
}
static __declspec(noinline) Word call_identity(Word entry, Word self, Word edx_value) {
    Word eax_value;
    __asm {
        mov ecx, self
        mov edx, edx_value
        call entry
        mov eax_value, eax
    }
    return eax_value;
}
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);
static void seed_fpu() {
    const WORD control = 0x007f;
    const Word seed = 0x3fc00000;
    __asm { fninit }
    for (int i = 0; i < 8; ++i) { __asm { fldz } }
    for (int i = 0; i < 8; ++i) { __asm { fstp st(0) } }
    __asm { fninit }
    __asm { fldcw control }
    __asm { fld dword ptr [seed] }
}
static void print_result(const char* kind, Word c, Word eax, HMODULE ani, const Word* globals,
                         const FpuImage& fpu) {
    std::printf("%s %u %08x", kind, c, eax == at(ani, 0x25bc8) ? 0x10025bc8 : eax);
    for (Word i = 0; i < 13; ++i) std::printf(" %08x", normalize(globals[i]));
    std::printf(" %04x %04x %04x ", fpu.control & 0xffff, fpu.status & 0xffff, fpu.tags & 0xffff);
    for (const auto& reg : fpu.st) for (BYTE byte : reg) std::printf("%02x", byte);
}
int wmain(int argc, wchar_t** argv) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    if (argc != 2) return 2;
    const auto ani = load_gog_animesh_image((std::filesystem::path(argv[1]) / L"AniMesh.dll").c_str());
    const auto terrain = GetModuleHandleW(L"Terrain.dll");
    if (!ani || !terrain) return 3;
    using Payload = Word (__fastcall*)(void*);
    using Lookup = Word (__fastcall*)(void*, Word*, Word);
    const auto payload = reinterpret_cast<Payload>(at(ani, 0x12530));
    const auto lookup = reinterpret_cast<Lookup>(at(ani, 0x5b40));
    auto* globals = reinterpret_cast<Word*>(at(ani, 0x25bc8));
    shared_result = globals;
    for (Word i = 0; i < 13; ++i) globals[i] = 0xa5a5a5a5;
    stream.fill(0xff);
    list.fill(0);
    put32(list.data(), 0);
    put32(list.data() + 4, 1); list[8] = 0x7a; list[9] = 0x22;
    put32(list.data() + 10, 2); list[14] = 0x55; list[15] = 0x33; list[16] = 0;
    put32(list.data() + 17, 0);
    owner[0] = ptr(stream.data()); owner[2] = ptr(records.data()); owner[8] = ptr(list.data());
    for (Word n = 0; n < 4; ++n) {
        Word* node = nodes.data() + n * 0x130 / 4;
        node[0] = 0x1010 + n; node[8 / 4] = n; node[0x14 / 4] = 0x2020 + n;
        node[0x18 / 4] = 0x3030 + n; node[0x1c / 4] = n == 2 ? 1 : n % 3;
        node[0x114 / 4] = 0x4040 + n; node[0x12c / 4] = ptr(owner.data());
        for (Word state = 0; state < 3; ++state) {
            const Word offset = 8 + 2 * (state * 5 + n * 19);
            put16(stream.data() + offset, n == 2 && state == 1 ? 0xffff : std::uint16_t((n + state) % 3));
        }
    }
    for (Word i = 0; i < 3; ++i) {
        Word* record = records.data() + i * 0x44 / 4;
        record[0x30 / 4] = 0x3fa00000 + i * 0x00800000;
        record[0x34 / 4] = 0xc0200000 + i * 0x00800000;
    }
    mesh[0x1a8 / 4] = ptr(nodes.data()); mesh[0x1ac / 4] = 4;
    mesh[0x158 / 4] = 0x3fc00000; mesh[0x15c / 4] = 0x40000000;
    mesh[0x160 / 4] = 0x3f000000;
    for (Word n = 0; n < 4; ++n) {
        Word* node = nodes.data() + n * 0x130 / 4;
        std::printf("L %u %08x\n", n, normalize(payload(node)));
    }
    const std::array<std::array<Word, 2>, 11> cases = {{
        {{0,0}}, {{1,0x10}}, {{2,4}}, {{3,0x1c}}, {{1,8}}, {{0,4}},
        {{2,0x14}}, {{4,0x1c}}, {{UINT32_MAX,0}}, {{3,0x10}}, {{0,0x10000000}}
    }};
    for (Word c = 0; c < cases.size(); ++c) {
        pair = {0x87654321, cases[c][0]};
        FpuImage fpu{};
        seed_fpu();
        const Word eax = lookup(mesh.data(), pair.data(), cases[c][1]);
        __asm { fnsave fpu }
        print_result("C", c, eax, ani, globals, fpu);
        std::puts("");
    }
    // Exercise the refresh boundary independently of its already-tested body.
    Word saved = 0;
    patch_refresh(ani, reinterpret_cast<const void*>(refresh_callback), saved);
    for (Word variant = 0; variant < 12; ++variant) {
        for (Word mode = 0; mode < 32; ++mode) {
            const Word c = variant * 32 + mode;
            current_index = (variant + mode) % 6;
            pair = {0x87654321, current_index}; refresh_count = 0;
            for (Word i = 0; i < 13; ++i) globals[i] = 0xa5a5a5a5;
            mesh[0x158 / 4] = float_bits[variant];
            mesh[0x15c / 4] = float_bits[(variant + 3) % 12];
            mesh[0x160 / 4] = float_bits[(variant + 7) % 12];
            stream.fill(0xff); list.fill(0xcd);
            Word cursor = 0;
            for (Word n = 0; n < 4; ++n) {
                Word* node = nodes.data() + n * 0x130 / 4;
                node[8 / 4] = n; node[0x1c / 4] = (n + variant) % 3;
                for (Word state = 0; state < 3; ++state) {
                    const auto slot = state < variant % 4 ? std::uint16_t((n + state) % 3) : std::uint16_t(0xffff);
                    put16(stream.data() + 8 + 2 * (state * 5 + n * 19), slot);
                }
                const Word len = (variant + n * 3) % 4;
                put32(list.data() + cursor, len); cursor += 4;
                if (len) {
                    for (Word k = 0; k <= len; ++k) list[cursor + k] = BYTE(0x40 + n * 8 + k);
                    cursor += len + 1;
                }
            }
            put32(list.data() + cursor, 0);
            for (Word i = 0; i < 3; ++i) {
                Word* record = records.data() + i * 0x44 / 4;
                record[0x30 / 4] = float_bits[(variant + i * 3) % 12];
                record[0x34 / 4] = float_bits[(variant + i * 5 + 1) % 12];
            }
            FpuImage fpu{};
            seed_fpu();
            const Word eax = lookup(mesh.data(), pair.data(), mode);
            __asm { fnsave fpu }
            print_result("G", c, eax, ani, globals, fpu);
            std::printf(" %u %08x\n", refresh_count,
                        current_index < 4 ? nodes[current_index * 0x130 / 4 + 8 / 4] : UINT32_MAX);
        }
    }
    patch_refresh(ani, nullptr, saved);
    identity_table[0x24 / 4] = ptr(reinterpret_cast<void*>(identity_callback));
    identity[0] = ptr(identity_table.data()); building[0x30 / 4] = ptr(identity.data());
    const Word eax = call_identity(at(terrain, 0x33540), ptr(building.data()), 0x12345678);
    CHECK(seen_eax == ptr(identity_table.data()) && seen_ecx == ptr(identity.data()));
    std::printf("T %08x %08x %08x %08x\n", eax, 1u, 2u, seen_edx);
    // The building setter dispatches to the primary scene's real +0x17d70.
    std::array<Word, 0x130 / 4> state_scene{};
    std::array<Word, 0x2c / sizeof(Word)> state_table{};
    state_scene[0] = ptr(state_table.data());
    state_table.at(0x28 / sizeof(Word)) = at(ani, 0x17d70);
    building[0x30 / 4] = ptr(state_scene.data());
    using SetBuilding = Word (__stdcall*)(Word*, Word);
    const auto set_building = reinterpret_cast<SetBuilding>(at(terrain, 0x33550));
    for (const Word value : {0u, 1u, 0x80000000u, 0x7fc12345u, 0xffffffffu}) {
        auto expected = state_scene;
        expected[0x120 / 4] = value;
        const Word result = set_building(building.data(), value);
        CHECK(result == ptr(state_scene.data()) && state_scene == expected);
        const Word normalized_result = result == ptr(state_scene.data()) ? 0x60000000u : result;
        std::printf("U %08x %08x\n", state_scene[0x120 / 4], normalized_result);
    }
    FreeLibrary(ani);
    return 0;
}
