// x86 oracle for the HallWay position and description methods.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>

using Word = std::uint32_t;
using Table = std::array<Word, 16>;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word at(HMODULE module, Word rva) { return ptr(module) + rva; }
static void check(bool value, int line) {
    if (value) return;
    std::fprintf(stderr, "check at line %d\n", line);
    std::abort();
}
#define CHECK(x) check((x), __LINE__)

static std::array<Word, 0x40 / 4> building;
static std::array<Word, 0x220 / 4> mesh;
static std::array<Word, 0x80 / 4> hall;
static std::array<Word, 3 * 0x5c / 4> rows;
static std::array<Word, 2 * 0x130 / 4> nodes;
static std::array<Word, 12> matrix;
static std::array<Word, 3> table_owner;
static std::array<std::uint16_t, 16> table_data;
static Table identity_table, outer_table, provider_table, hall_table;
static std::array<Word, 1> identity_object, outer_object, provider_object;
static Word scenario, queries, matrices, identities, positions;
static Word fault_site;
static Word* fault_output;

static Word __fastcall query_outer(void* self, Word iid, Word* output_arg) {
    CHECK(self == outer_object.data() && iid == 0xb && *output_arg == ptr(hall.data()));
    ++queries;
    *output_arg = ptr(provider_object.data());
    return scenario == 7 ? 0 : 0x80000001;
}
static Word __stdcall query_matrix(void* self, Word joint, Word selector, Word* output_arg) {
    CHECK(self == provider_object.data() && joint == 0 && selector == 2);
    CHECK(*output_arg == ptr(matrix.data()));
    ++matrices;
    if (scenario == 6) *output_arg = ptr(nodes.data() + 0x20 / 4);
    return 0x80000000;
}
static Word __fastcall get_identity(void* self, Word) {
    CHECK(self == identity_object.data());
    ++identities;
    if (scenario == 4) rows[0x5c / 4 + 0x14 / 4] = 1;
    if (scenario == 10) rows[0x5c / 4 + 0x14 / 4] = 2;
    return 0x12345678;
}
static Word __stdcall alternate_position(void* self, Word index, Word* output_arg) {
    CHECK(self == hall.data() && index == 1);
    ++positions;
    output_arg[0] = 7; output_arg[1] = 8; output_arg[2] = 9;
    return 0x80000001;
}

// ECX is the caller's live value, which A760 saves as the matrix output slot.
static __declspec(noinline) Word invoke(Word entry, Word self, Word index, Word output_arg, Word ecx_value) {
    Word result;
    __asm {
        mov ecx, ecx_value
        push output_arg
        push index
        push self
        call entry
        mov result, eax
    }
    return result;
}
static LONG CALLBACK on_exception(EXCEPTION_POINTERS* exception) {
    const auto* c = exception->ContextRecord;
    if (scenario == 10 && ptr(exception->ExceptionRecord->ExceptionAddress) == fault_site
        && exception->ExceptionRecord->ExceptionCode == EXCEPTION_ACCESS_VIOLATION) {
        CHECK(exception->ExceptionRecord->ExceptionInformation[1] == 8);
        std::printf("F %u a73e 00000008", scenario);
        for (int i = -1; i < 12; ++i) std::printf(" %08x", fault_output[i]);
        std::printf(" %u %u %u %u\n", queries, matrices, identities, positions);
        ExitProcess(0);
    }
    std::fprintf(stderr, "exception %08lx at %08lx eax=%08lx ecx=%08lx edx=%08lx\n",
        exception->ExceptionRecord->ExceptionCode, c->Eip, c->Eax, c->Ecx, c->Edx);
    ExitProcess(9);
}
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);

int wmain(int argc, wchar_t** argv) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    AddVectoredExceptionHandler(1, on_exception);
    if (argc != 2) return 2;
    const auto mesh_module = load_gog_animesh_image((std::filesystem::path(argv[1]) / L"AniMesh.dll").c_str());
    const auto areal = GetModuleHandleW(L"ArealMap.dll");
    const auto terrain = GetModuleHandleW(L"Terrain.dll");
    const auto ngi = GetModuleHandleW(L"Ngi32.dll");
    if (!mesh_module || !areal || !terrain || !ngi) return 3;
    fault_site = at(areal, 0xa73e);
    const Word fast = *reinterpret_cast<const Word*>(at(areal, 0x390e8));
    CHECK(fast == at(ngi, 0x3a058));
    CHECK(*reinterpret_cast<const Word*>(fast + 0x18) == at(ngi, 0x23fc0));
    CHECK(*reinterpret_cast<const Word*>(at(areal, 0x39420) + 0x10) == at(areal, 0xa6c0));
    CHECK(*reinterpret_cast<const Word*>(at(areal, 0x39420) + 0x14) == at(areal, 0xa760));
    CHECK(*reinterpret_cast<const Word*>(at(terrain, 0x6551c)) == at(terrain, 0x33ab0));
    CHECK(*reinterpret_cast<const Word*>(at(terrain, 0x654f4)) == at(terrain, 0x339f0));
    CHECK(*reinterpret_cast<const Word*>(at(mesh_module, 0x2057c)) == at(mesh_module, 0x6f70));
    CHECK(*reinterpret_cast<const Word*>(at(mesh_module, 0x201d4)) == at(mesh_module, 0x1320));
    CHECK(*reinterpret_cast<const Word*>(at(mesh_module, 0x2057c) + 0x10) == at(mesh_module, 0x5320));
    CHECK(*reinterpret_cast<const Word*>(at(mesh_module, 0x2057c) + 0x74) == at(mesh_module, 0x5b40));

    identity_table[0x24 / 4] = ptr(reinterpret_cast<void*>(get_identity));
    outer_table[0] = ptr(reinterpret_cast<void*>(query_outer));
    provider_table[0x10 / 4] = ptr(reinterpret_cast<void*>(query_matrix));
    identity_object[0] = ptr(identity_table.data());
    outer_object[0] = ptr(outer_table.data());
    provider_object[0] = ptr(provider_table.data());
    std::memcpy(hall_table.data(), reinterpret_cast<const void*>(at(areal, 0x39420)), sizeof(hall_table));
    table_owner[0] = ptr(table_data.data());
    table_data[4] = 0xffff;
    table_data[9] = 0xffff;
    const Word matrix_values[] = {
        0x3f800000,0,0,0x41200000, 0,0x3f800000,0,0x41a00000,
        0,0,0x3f800000,0x41f00000
    };
    std::memcpy(matrix.data(), matrix_values, sizeof(matrix_values));
    for (Word i = 0; i < 2; ++i) {
        Word* node = nodes.data() + i * 0x130 / 4;
        std::memcpy(node + 0x20 / 4, matrix_values, sizeof(matrix_values));
        node[0x1c / 4] = i;
        node[0x12c / 4] = ptr(table_owner.data());
    }
    building[0] = at(terrain, 0x6551c);
    building[2] = at(terrain, 0x654f4);
    building[0x34 / 4] = ptr(mesh.data());
    mesh[0] = at(mesh_module, 0x2057c);
    mesh[0x14 / 4] = at(mesh_module, 0x201d4);
    mesh[0x1a8 / 4] = ptr(nodes.data());
    mesh[0x1ac / 4] = 2;
    hall[0] = at(areal, 0x39420);
    hall[0x08 / 4] = ptr(building.data());
    hall[0x10 / 4] = ptr(identity_object.data());
    hall[0x14 / 4] = ptr(mesh.data());
    hall[0x28 / 4] = ptr(rows.data());

    for (scenario = 0; scenario < 11; ++scenario) {
        Word* row = rows.data() + 0x5c / 4;
        std::memset(row, 0, 2 * 0x5c);
        row[1] = 0x3fc00000; row[2] = 0xc0200000; row[3] = 0x40500000;
        row[0x10 / 4] = 0xa0a0a0a0;
        row[0x14 / 4] = 0;
        row[0x1c / 4] = scenario == 4 ? UINT32_MAX : scenario == 3 ? 0 : 3;
        row[0x24 / 4] = 0x1234;
        row[0x4c / 4] = 0x5678; row[0x50 / 4] = 0x9abc; row[0x58 / 4] = 0xdef0;
        if (scenario == 6) row[2] = 0x7fc12345;
        building[0x14 / 4] = scenario >= 5 && scenario <= 7 ? ptr(outer_object.data()) : 0;
        mesh[0x14 / 4 + 0x1c4 / 4] = scenario == 1 || scenario == 3 ? 0 : ptr(mesh.data());
        hall[0] = at(areal, 0x39420);
        if (scenario == 8) {
            hall_table[0x14 / 4] = ptr(reinterpret_cast<void*>(alternate_position));
            hall[0] = ptr(hall_table.data());
        }
        queries = matrices = identities = positions = 0;
        std::array<Word, 13> output;
        output.fill(0x77777777);
        Word* destination = output.data() + 1;
        if (scenario == 9) {
            row[0x34 / 4] = row[0x64 / 4] = 0x77777777;
            destination = row + 0x38 / 4;
        }
        fault_output = destination;
        const WORD cw = 0x007f;
        const Word seed = 0x3fc00000;
        FpuImage fpu{};
        __asm { fninit }
        for (int i = 0; i < 8; ++i) {
            __asm { fldz }
        }
        for (int i = 0; i < 8; ++i) {
            __asm { fstp st(0) }
        }
        __asm { fninit }
        __asm { fldcw cw }
        __asm { fld dword ptr [seed] }
        const bool describe = (scenario >= 2 && scenario <= 4) || scenario >= 8;
        const Word eax = invoke(at(areal, describe ? 0xa6c0 : 0xa760), ptr(hall.data()),
            1, ptr(destination), ptr(matrix.data()));
        __asm { fnsave fpu }
        std::printf("C %u %08x", scenario, eax);
        for (int i = -1; i < 12; ++i) std::printf(" %08x", destination[i]);
        std::printf(" %04x %04x %04x ", fpu.control & 0xffff, fpu.status & 0xffff, fpu.tags & 0xffff);
        for (const auto& reg : fpu.st) for (BYTE byte : reg) std::printf("%02x", byte);
        std::printf(" %u %u %u %u\n", queries, matrices, identities, positions);
    }
    FreeLibrary(mesh_module);
    return 0;
}
