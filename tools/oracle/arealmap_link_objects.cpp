// x86 oracle for the class-3 object calls made by ArealMap 0x23240.
// All virtual receivers are synthetic. The called methods are from the
// SHA-256 checked GOG images.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <filesystem>

using Word = std::uint32_t;
using Table = std::array<Word, 32>;
using Query = Word (__fastcall*)(void*, Word, Word*);
using Count = Word (__stdcall*)(void*);
using Item = Word (__stdcall*)(void*, Word);

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word at(HMODULE module, Word rva) { return ptr(module) + rva; }
static void check(bool condition, int line) {
    if (condition) return;
    std::fprintf(stderr, "check at line %d\n", line);
    std::abort();
}
#define CHECK(x) check((x), __LINE__)

static std::array<Word, 0x40 / 4> building;
static std::array<Word, 0x900 / 4> mesh;
static std::array<Word, 0x80 / 4> hall;
static std::array<Word, 0xb00 / 4> owner;
static std::array<Word, 3 * 0x38 / 4> points;
static Table delegate_table;
static std::array<Word, 1> delegate_object;
static Word event_count;

static void event(Word n) {
    CHECK(n == 1);
    ++event_count;
}
static Word __fastcall delegate(void* self, Word iid, Word* out) {
    CHECK(self == delegate_object.data());
    CHECK(iid == 0x10 || iid == 0x303);
    event(1);
    *out = 0xfeed;
    return 0x80000001;
}
static LONG CALLBACK on_exception(EXCEPTION_POINTERS* exception) {
    const auto* c = exception->ContextRecord;
    std::fprintf(stderr, "exception %08lx at %08lx eax=%08lx ecx=%08lx edx=%08lx esp=%08lx access=%08lx\n",
        exception->ExceptionRecord->ExceptionCode, c->Eip, c->Eax, c->Ecx, c->Edx, c->Esp,
        exception->ExceptionRecord->ExceptionInformation[1]);
    ExitProcess(9);
}
static void print_word(Word value) { std::printf(" %08x", value); }

static HMODULE load_image(const std::filesystem::path& root, const wchar_t* name, DWORD size,
                          const std::array<BYTE, 32>& sha) {
    return map_gog_image((root / name).c_str(), size, sha);
}

int wmain(int argc, wchar_t** argv) {
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    AddVectoredExceptionHandler(1, on_exception);
    if (argc != 2) return 2;
    const std::filesystem::path root(argv[1]);
    constexpr std::array<BYTE, 32> sha0 = {0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe, 0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96, 0xab, 0x46, 0xda, 0x77, 0x99, 0xf2, 0x5a, 0x15, 0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad};
    const auto terrain = load_image(root, L"Terrain.dll", 499712, sha0);
    constexpr std::array<BYTE, 32> sha1 = {0xa2, 0x5f, 0x92, 0x54, 0xeb, 0xb3, 0x39, 0xd7, 0x0e, 0x2e, 0x07, 0xc8, 0x12, 0x19, 0x50, 0x19, 0x1e, 0x95, 0x84, 0xca, 0x08, 0x58, 0xd8, 0xe9, 0xc2, 0xe2, 0xb6, 0xc6, 0x71, 0xed, 0xf6, 0xea};
    const auto areal = load_image(root, L"ArealMap.dll", 294912, sha1);
    constexpr std::array<BYTE, 32> sha2 = {0xdd, 0xfb, 0xdb, 0xde, 0x07, 0x83, 0x23, 0x58, 0xfe, 0x6e, 0x35, 0xe0, 0x1c, 0x8d, 0xba, 0x9b, 0x58, 0xe7, 0x31, 0x37, 0x89, 0x49, 0x8b, 0x60, 0x49, 0xed, 0x51, 0xd4, 0xed, 0x9b, 0xaf, 0x99};
    const auto behaviour = load_image(root, L"Behavior.dll", 446464, sha2);
    constexpr std::array<BYTE, 32> sha3 = {0x65, 0x65, 0x9b, 0xf6, 0x7f, 0x20, 0xe5, 0xbe, 0x77, 0xd6, 0x7a, 0x5b, 0x2f, 0x59, 0x96, 0x8f, 0x61, 0xb9, 0x42, 0x93, 0x14, 0x38, 0x07, 0xfa, 0x59, 0xca, 0x45, 0x1c, 0x56, 0x0c, 0x4f, 0x7e};
    const auto mesh_image = load_image(root, L"AniMesh.dll", 172032, sha3);
    if (!terrain || !areal || !behaviour || !mesh_image) return 3;

    delegate_table[0] = ptr(reinterpret_cast<void*>(delegate));
    delegate_object[0] = ptr(delegate_table.data());
    building[0] = at(terrain, 0x6551c);
    building[2] = at(terrain, 0x654f4);
    building[0x34 / 4] = ptr(mesh.data());
    mesh[0] = at(mesh_image, 0x2057c);
    mesh[0x14 / 4] = at(mesh_image, 0x201d4);
    mesh[(0x14 + 0x1d8) / 4] = ptr(owner.data());
    mesh[(0x14 + 0x3e4) / 4] = ptr(hall.data());
    const auto building_query = reinterpret_cast<Query>(at(terrain, 0x33ab0));
    for (Word i = 0; i < 5; ++i) {
        building[0x14 / 4] = i == 3 ? ptr(delegate_object.data()) : 0;
        mesh[0x18 / 4] = i == 4 ? ptr(delegate_object.data()) : 0;
        mesh[(0x14 + 0x3e4) / 4] = i == 2 ? 0 : ptr(hall.data());
        Word out = 0x7777;
        event_count = 0;
        const Word iid = i == 0 || i == 3 ? 0x10 : 0x303;
        const Word eax = building_query(building.data(), iid, &out);
        const Word normalized = out == ptr(owner.data()) ? 1 : out == ptr(hall.data()) ? 2 : out;
        std::printf("B %u", i); print_word(eax); print_word(normalized); print_word(event_count); std::puts("");
    }
    building[0x14 / 4] = 0; mesh[0x18 / 4] = 0;
    const Word local_ids[] = {0, 6, 0x11, 0x17, 0x18};
    const Word local_offsets[] = {0, 0, 4, 0xc, 0x10};
    for (Word i = 0; i < 5; ++i) {
        Word out = 0x7777;
        const Word eax = building_query(building.data(), local_ids[i], &out);
        CHECK(out == ptr(building.data()) + local_offsets[i]);
        std::printf("L %u", i); print_word(eax); print_word(local_offsets[i]); std::puts("");
    }

    hall[0] = at(areal, 0x39420);
    hall[1] = at(areal, 0x39418);
    const auto hall_query = reinterpret_cast<Query>(at(areal, 0xab10));
    for (Word i = 0; i < 4; ++i) {
        hall[2] = i == 3 ? ptr(delegate_object.data()) : 0;
        Word out = 0x7777;
        event_count = 0;
        const Word eax = hall_query(hall.data(), i == 0 ? 0 : i == 1 ? 0x303 : 0x10, &out);
        const Word normalized = out == ptr(hall.data()) ? 2 : out;
        std::printf("H %u", i); print_word(eax); print_word(normalized); print_word(event_count); std::puts("");
    }
    hall[2] = 0;
    hall[0x50 / 4] = ptr(points.data());
    owner[0] = at(behaviour, 0x59250);
    const auto id_call = reinterpret_cast<Count>(*reinterpret_cast<Word*>(owner[0] + 0x30));
    const auto count_call = reinterpret_cast<Count>(*reinterpret_cast<Word*>(hall[0] + 0x18));
    const auto item_call = reinterpret_cast<Item>(*reinterpret_cast<Word*>(hall[0] + 0x1c));
    const Word ids[] = {0, 0x12345678, UINT32_MAX, 0x80000000};
    const Word counts[] = {0, 3, UINT32_MAX, 0x80000000};
    const Word indices[] = {0, 1, UINT32_MAX};
    for (Word c = 0; c < 4; ++c) {
        owner[0xaf8 / 4] = ids[c]; hall[0x48 / 4] = counts[c];
        std::printf("S %u", c); print_word(id_call(owner.data())); print_word(count_call(hall.data()));
        for (Word index : indices) print_word(item_call(hall.data(), index) - ptr(points.data()));
        std::puts("");
    }

    FreeLibrary(mesh_image);
    FreeLibrary(behaviour);
    FreeLibrary(areal);
    FreeLibrary(terrain);
    return 0;
}
