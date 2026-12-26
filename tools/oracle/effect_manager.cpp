// Effect.dll 0x3ae0, 0x140c0 and 0x3ca0, standalone x86 oracle.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\effect_manager.cpp /Fo:target\oracle\effect_manager.obj /Fe:target\oracle\effect_manager.exe
// target\oracle\effect_manager.exe "C:\GOG Games\Parkan - Iron Strategy\Effect.dll" --stdio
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
using Storage = std::array<Word, 50>;
struct Request {
    Word operation, p0, p1, scene_index, out_index, id, fail, touch;
    Storage storage;
};
struct Response {
    Word eax, calls, new_site, new_size;
    Storage at_new, storage;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 232 && sizeof(Response) == 416);

static Request input;
static Response output;
static Storage storage;
static BYTE* image;
static constexpr Word HeapHandle = 0x12345678;
static constexpr Word Object = 0x30000;
static constexpr Word Scene = 0x76543210;
static std::array<std::array<Word, 4>, 4> scenes{};

static void check(bool ok) {
    if (!ok) std::abort();
}
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word& cell(Word rva) { return *reinterpret_cast<Word*>(image + rva); }

// Intercept only Effect's HeapAlloc import. The native CRT still rounds the
// request, handles failure and returns to CreateFxManager itself.
static __declspec(noinline) void* WINAPI heap_alloc(HANDLE handle, DWORD flags, SIZE_T size) {
    const auto* stack = static_cast<const Word*>(_AddressOfReturnAddress());
    check(stack[0] == ptr(image + 0x15288) && stack[5] == ptr(image + 0x151fa) &&
          stack[7] == ptr(image + 0x1485f) && stack[10] == ptr(image + 0x140ca));
    check(ptr(handle) == HeapHandle && flags == 0 && size == 0xc0 && stack[11] == 0xb8);
    ++output.calls;
    output.new_site = stack[10] - ptr(image) - 5;
    output.new_size = stack[11];
    output.at_new = storage;
    if (input.touch) {
        storage[1] ^= 0x12345678;
        storage[48] ^= 0x87654321;
    }
    return input.fail ? nullptr : &storage[2];
}

static Word normalize_object(Word value, Word offset) {
    if (!value) return 0;
    check(value == ptr(&storage[2]) + offset);
    return Object + offset;
}

static Word normalize_table(Word value) {
    constexpr Word tables[] = {0x1e470, 0x1e478, 0x1e4cc, 0x1e4d0, 0x1e4d4, 0x1e4d8, 0x1e4e0};
    for (Word rva : tables) {
        if (value == ptr(image + rva)) return 0x10000000 + rva;
    }
    return value;
}

static bool run() {
    if (input.operation > 2 || input.fail > 1 || input.touch > 1 ||
        input.scene_index >= scenes.size() || input.out_index >= 46) return false;
    output = {};
    storage = input.storage;
    using Construct = Word(__thiscall*)(Word*, Word);
    using Factory = Word(__stdcall*)(Word, Word, Word);
    using Query = Word(__fastcall*)(Word, Word, Word*);
    const auto construct = reinterpret_cast<Construct>(image + 0x3ae0);
    const auto scene = ptr(&scenes[input.scene_index]);
    if (input.operation == 0) {
        const Word result = construct(&storage[2], scene);
        output.eax = normalize_object(result, 0);
    } else if (input.operation == 1) {
        const Word result = reinterpret_cast<Factory>(image + 0x140c0)(input.p0, input.p1, scene);
        output.eax = normalize_object(result, 4);
    } else {
        std::array<Word, 46> receiver{};
        const Word owner = construct(receiver.data(), scene);
        check(owner == ptr(receiver.data()) && receiver[1] == ptr(image + 0x1e470));
        const Word entry = *reinterpret_cast<const Word*>(receiver[1]);
        check(entry == ptr(image + 0x3ca0));
        const auto before = receiver;
        Word& dest = storage[2 + input.out_index];
        output.eax = reinterpret_cast<Query>(entry)(owner + 4, input.id, &dest);
        if (output.eax) {
            check(dest == owner);
            dest = Object;
        }
        check(before == receiver);
    }
    output.storage = storage;
    if (input.operation == 0 || (input.operation == 1 && output.eax)) {
        constexpr unsigned slots[] = {0, 1, 0x44 / 4, 0x54 / 4, 0x64 / 4, 0x74 / 4, 0x84 / 4};
        for (unsigned slot : slots) output.storage[slot + 2] = normalize_table(output.storage[slot + 2]);
        check(output.storage[4] == scene);
        output.storage[4] = Scene + input.scene_index * 0x1000;
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0x38, 0x6a, 0x3e, 0x8d, 0xb1, 0xce, 0x23, 0xf6, 0x19, 0x57, 0x82, 0x5d, 0x63, 0x3c, 0x7d, 0xae,
        0x1e, 0xd4, 0x0c, 0x25, 0xca, 0xb0, 0xcf, 0x10, 0xa5, 0x34, 0x38, 0x5f, 0xd7, 0xce, 0xe7, 0x89};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 163840, sha));
    if (!image) return 2;
    check(cell(0x281c8) == 0 && cell(0x26ddc) == 0);
    cell(0x281c4) = HeapHandle;
    DWORD protection{}, unused{};
    check(VirtualProtect(image + 0x1e044, sizeof(Word), PAGE_READWRITE, &protection) != 0);
    cell(0x1e044) = reinterpret_cast<Word>(heap_alloc);
    check(VirtualProtect(image + 0x1e044, sizeof(Word), protection, &unused) != 0);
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
