// Control.dll 0x1cd50, 0x1cdb0 and 0x325d0, standalone x86 oracle.
// Build with the x86 MSVC tools. Run with Control.dll and --stdio.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
using Storage = std::array<Word, 21>;
struct Request {
    Word operation, scene, id, fail, touch, out;
    Storage storage;
};
struct Response {
    Word eax, calls, new_site, new_size, out;
    Storage at_new, storage;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 108 && sizeof(Response) == 188);

static Request input;
static Response output;
alignas(8) static Storage storage;
static BYTE* image;
static HANDLE process_heap;
static bool real_roundtrip;
static Word roundtrip_stage, real_owner;
// Each scene has a distinct, aligned, live address for the stored pointer.
alignas(4) static std::array<std::array<Word, 4>, 4> scenes;
static constexpr Word Object = 0x30000;
static constexpr Word Scene = 0x0afd65b4;

static void check(bool ok) {
    if (!ok) std::abort();
}
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word& cell(Word rva) { return *reinterpret_cast<Word*>(image + rva); }

static void check_owner(const Word* owner) {
    constexpr Word tables[] = {0x3c178, 0x3c170, 0x3c1a0, 0x3c19c};
    constexpr Word slots[] = {0, 1, 0x1c / 4, 0x2c / 4};
    for (unsigned i = 0; i < 4; ++i) check(owner[slots[i]] == ptr(image + tables[i]));
    check(owner[2] == ptr(&scenes[input.scene]));
    for (unsigned i = 3; i < 17; ++i) {
        if (i != 7 && i != 11) check(owner[i] == 0);
    }
}

// Interpose only the imported Win32 allocator. The factory and CRT execute
// their original instructions, including the allocation-size rounding.
static __declspec(noinline) void* WINAPI heap_alloc(HANDLE handle, DWORD flags, SIZE_T size) {
    const auto* stack = static_cast<const Word*>(_AddressOfReturnAddress());
    check(stack[0] == ptr(image + 0x33ea0) && stack[5] == ptr(image + 0x33e12) &&
          stack[7] == ptr(image + 0x32df8) && stack[10] == ptr(image + 0x325d7));
    check(handle == process_heap && flags == 0 && size == 0x50 && stack[11] == 0x44);
    ++output.calls;
    output.new_site = stack[10] - ptr(image) - 5;
    output.new_size = stack[11];
    output.at_new = storage;
    if (real_roundtrip) {
        check(roundtrip_stage == 0);
        void* allocation = HeapAlloc(handle, flags, size);
        check(allocation != nullptr);
        std::memset(allocation, 0xa5, size);
        real_owner = ptr(allocation);
        roundtrip_stage = 1;
        return allocation;
    }
    if (input.touch) {
        storage[1] ^= 0x12345678;
        storage[19] ^= 0x87654321;
    }
    return input.fail ? nullptr : &storage[2];
}

static __declspec(noinline) BOOL WINAPI heap_free(HANDLE handle, DWORD flags, void* allocation) {
    const auto* stack = static_cast<const Word*>(_AddressOfReturnAddress());
    check(real_roundtrip && roundtrip_stage == 1);
    check(stack[0] == ptr(image + 0x33ded) && handle == process_heap && flags == 0);
    check(ptr(allocation) == real_owner);
    // The object is still alive here. Never inspect it after HeapFree.
    check_owner(static_cast<const Word*>(allocation));
    roundtrip_stage = 2;
    const BOOL result = HeapFree(handle, flags, allocation);
    check(result != 0);
    roundtrip_stage = 3;
    return result;
}

static void check_real_roundtrip() {
    real_roundtrip = true;
    input = {};
    output = {};
    using Factory = Word(__stdcall*)(Word);
    using Query = Word(__fastcall*)(Word, Word, Word*);
    using Release = Word(__fastcall*)(Word, Word);
    const Word secondary = reinterpret_cast<Factory>(image + 0x325d0)(ptr(&scenes[0]));
    check(roundtrip_stage == 1 && secondary == real_owner + 4);
    const auto* owner = reinterpret_cast<const Word*>(real_owner);
    check_owner(owner);
    const auto* bytes = reinterpret_cast<const unsigned char*>(owner);
    for (unsigned i = 0x44; i < 0x50; ++i) check(bytes[i] == 0xa5);
    const Word query = *reinterpret_cast<const Word*>(owner[1]);
    check(query == ptr(image + 0x1cdb0));
    Word queried_owner = 0;
    check(reinterpret_cast<Query>(query)(secondary, 0x203, &queried_owner) == 1);
    check(queried_owner == real_owner);
    const Word table = owner[0];
    check(table == ptr(image + 0x3c178));
    const Word release = *reinterpret_cast<const Word*>(table + 4);
    check(release == ptr(image + 0x1cdf0));
    check(*reinterpret_cast<const Word*>(table + 0x20) == ptr(image + 0x1d5d0));
    check(reinterpret_cast<Release>(release)(real_owner, 0) == 0);
    check(roundtrip_stage == 3 && output.calls == 1);
    real_roundtrip = false;
}

static Word normalize_object(Word value, Word offset) {
    if (!value) return 0;
    check(value == ptr(&storage[2]) + offset);
    return Object + offset;
}

static void normalize_constructed() {
    constexpr Word slots[] = {0, 1, 0x1c / 4, 0x2c / 4};
    constexpr Word tables[] = {0x3c178, 0x3c170, 0x3c1a0, 0x3c19c};
    for (unsigned i = 0; i < 4; ++i) {
        check(output.storage[2 + slots[i]] == ptr(image + tables[i]));
        output.storage[2 + slots[i]] = 0x10000000 + tables[i];
    }
    check(output.storage[4] == ptr(&scenes[input.scene]));
    output.storage[4] = Scene + input.scene * 0x1000;
}

static bool run() {
    if (input.operation > 2 || input.scene >= scenes.size() || input.fail > 1 || input.touch > 1)
        return false;
    output = {};
    storage = input.storage;
    Word out = input.out;
    using Construct = Word(__thiscall*)(Word*, Word);
    using Factory = Word(__stdcall*)(Word);
    using Query = Word(__fastcall*)(Word, Word, Word*);
    bool constructed = false;
    if (input.operation == 0) {
        output.eax = normalize_object(reinterpret_cast<Construct>(image + 0x1cd50)(
                                          &storage[2], ptr(&scenes[input.scene])), 0);
        constructed = true;
    } else if (input.operation == 1) {
        output.eax = normalize_object(reinterpret_cast<Factory>(image + 0x325d0)(
                                          ptr(&scenes[input.scene])), 4);
        constructed = output.eax != 0;
    } else {
        const Word owner = reinterpret_cast<Construct>(image + 0x1cd50)(
            &storage[2], ptr(&scenes[input.scene]));
        check(owner == ptr(&storage[2]) && storage[3] == ptr(image + 0x3c170));
        const Word entry = *reinterpret_cast<const Word*>(storage[3]);
        check(entry == ptr(image + 0x1cdb0));
        output.eax = reinterpret_cast<Query>(entry)(owner + 4, input.id, &out);
        if (output.eax) out = normalize_object(out, 0);
        constructed = true;
    }
    output.out = out;
    output.storage = storage;
    if (constructed) normalize_constructed();
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54, 0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16, 0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    check(image[0x325d2] == 0xe8);
    const auto original = *reinterpret_cast<const std::int32_t*>(image + 0x325d3);
    check(ptr(image + 0x325d7) + original == ptr(image + 0x32ded));
    check(cell(0x49ac4) == 0 && cell(0x49ac8) == 0 && cell(0x49710) == 0);
    process_heap = GetProcessHeap();
    check(process_heap != nullptr);
    cell(0x49ac4) = ptr(process_heap);
    DWORD protection{}, unused{};
    check(VirtualProtect(image + 0x3b050, 2 * sizeof(Word), PAGE_READWRITE, &protection) != 0);
    cell(0x3b050) = reinterpret_cast<Word>(heap_free);
    cell(0x3b054) = reinterpret_cast<Word>(heap_alloc);
    check(VirtualProtect(image + 0x3b050, 2 * sizeof(Word), protection, &unused) != 0);
    check_real_roundtrip();
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    if (std::fflush(stdout)) return 6;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
