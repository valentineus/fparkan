// SHA-checked x86 oracle for Control.dll +0x1cdf0 and +0x1d5d0.
// Intercept only the three delete calls. The object remains readable so each
// call can record its complete state and the caller can inspect the final bytes.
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
struct Request { Word op, flags, first, second; Storage words; };
struct Event { Word address, site; std::array<Word, 17> object; };
struct Response { Word eax, count; std::array<Event, 3> events; Storage words; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 25 * 4 && sizeof(Response) == 80 * 4);

static constexpr Word Object = 0x30000, A = 0x40000, B = 0x50000, Image = 0x10000000;
static BYTE* image;
static Request input;
static Response output;
alignas(4) static Storage storage;
alignas(4) static std::array<Word, 4> first, second;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word selected(Word n) {
    check(n < 3);
    return n == 0 ? 0 : n == 1 ? ptr(first.data()) : ptr(second.data());
}
static Word normalize_pointer(Word p) {
    if (!p) return 0;
    if (p == ptr(&storage[2])) return Object;
    if (p == ptr(first.data())) return A;
    if (p == ptr(second.data())) return B;
    std::abort();
}
static Word normalize_table(Word p, Word rva) {
    check(p == ptr(image + rva));
    return Image + rva;
}
static std::array<Word, 17> snapshot(bool destroyed, bool second_table) {
    std::array<Word, 17> result{};
    std::memcpy(result.data(), &storage[2], sizeof(result));
    if (destroyed) {
        result[0] = normalize_table(result[0], 0x3c178);
        result[1] = normalize_table(result[1], 0x3c170);
        result[11] = normalize_table(result[11], 0x3c19c);
        if (second_table) result[7] = normalize_table(result[7], 0x3c1a0);
    } else if (input.op != 0) {
        result[0] = normalize_table(result[0], 0x3c178);
    }
    result[8] = normalize_pointer(result[8]);
    result[12] = normalize_pointer(result[12]);
    return result;
}

static __declspec(noinline) void __cdecl record_delete(Word address) {
    const Word ret = ptr(_ReturnAddress());
    check(output.count < output.events.size());
    check(ret == ptr(image + 0x1d5f4) || ret == ptr(image + 0x1d60b) ||
          ret == ptr(image + 0x1d61b));
    Event& event = output.events[output.count++];
    event.address = normalize_pointer(address);
    event.site = ret - ptr(image) - 5;
    event.object = snapshot(true, ret != ptr(image + 0x1d5f4));
}
static void patch_call(Word rva) {
    BYTE* at = image + rva;
    check(at[0] == 0xe8);
    Word displacement;
    std::memcpy(&displacement, at + 1, sizeof(displacement));
    check(ptr(at + 5) + displacement == ptr(image + 0x32de2));
    displacement = reinterpret_cast<Word>(record_delete) - ptr(at + 5);
    std::memcpy(at + 1, &displacement, sizeof(displacement));
}
static bool run() {
    if (input.op > 2 || input.first > 2 || input.second > 2) return false;
    output = {};
    storage = input.words;
    storage[2 + 8] = selected(input.first);
    storage[2 + 12] = selected(input.second);
    if (input.op != 0) storage[2] = ptr(image + 0x3c178);
    using Destroy = Word(__thiscall*)(Word*, Word);
    using Release = Word(__fastcall*)(Word*, Word);
    if (input.op == 0) {
        const Word result = reinterpret_cast<Destroy>(image + 0x1d5d0)(&storage[2], input.flags);
        output.eax = normalize_pointer(result);
    } else {
        const Word result = reinterpret_cast<Release>(image + 0x1cdf0)(
            input.op == 1 ? &storage[2] : nullptr, 0);
        output.eax = result;
    }
    output.words = storage;
    const auto object = snapshot(input.op != 2, true);
    std::memcpy(&output.words[2], object.data(), sizeof(object));
    return true;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    check(*reinterpret_cast<const Word*>(image + 0x3c178 + 0x20) == ptr(image + 0x1d5d0));
    DWORD protect{}, ignored{};
    check(VirtualProtect(image + 0x1d5ef, 0x2c, PAGE_EXECUTE_READWRITE, &protect) != 0);
    patch_call(0x1d5ef); patch_call(0x1d606); patch_call(0x1d616);
    FlushInstructionCache(GetCurrentProcess(), image + 0x1d5ef, 0x2c);
    check(VirtualProtect(image + 0x1d5ef, 0x2c, protect, &ignored) != 0);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    for (;;) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return std::fflush(stdout) ? 6 : 0;
}
