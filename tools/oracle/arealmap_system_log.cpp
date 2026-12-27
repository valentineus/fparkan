// ArealMap.dll 0x2d360. The two calls to 0x2db60 are intercepted as
// callbacks so that their effects on the logger can be controlled.
// Build with x86 MSVC /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Object = std::array<Word, 0x134 / 4>;
using Entry = Word (__thiscall*)(Word*, Word);
struct FpuState { Word cw, sw, tw, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuState) == 108);
struct SourceStorage { Word prefix; Object data; };
static SourceStorage storage;
static Object& source = storage.data;
static Object first, second;
static std::array<Word, 2> table_a, table_b;
static Word handle, image, mode, calls, event_count;
static std::array<std::array<Word, 8>, 10> events;

static void check(bool ok) { if (!ok) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word code(const void* p) { return ptr(p) - image; }
static Word norm(Word value) {
    if (!value) return 0;
    if (value == ptr(source.data())) return 0x4000;
    if (value == ptr(source.data()) - 4) return 0x3ffc;
    if (value == ptr(first.data())) return 0x5000;
    if (value == ptr(first.data()) + 1) return 0x5001;
    if (value == ptr(first.data()) + 3) return 0x5003;
    if (value == ptr(second.data())) return 0x6000;
    if (value == ptr(table_a.data())) return 0x7000;
    if (value == ptr(table_b.data())) return 0x7400;
    if (value == ptr(&handle)) return 0x8000;
    if (value >= image && value - image < 0x50000) return 0x10000000 + value - image;
    return value;
}
static void event(Word kind, Word site, Word receiver, Word method, Word arg) {
    check(event_count < events.size());
    events[event_count++] = {kind, site, receiver, method, arg,
        norm(source[1]), source[2], source[0x128 / 4]};
}
static Word open_impl(Word* self, Word method) {
    check(self == source.data());
    event(1, 0x2d3e7, 0x4000, method, 0);
    switch (mode) {
    case 1: source[0] = ptr(table_b.data()); source[1] = ptr(second.data()); break;
    case 2: source[2] = 0; break;
    case 3: source[2] = 3; break;
    case 4: source[0] = ptr(table_b.data()); source[1] = 0; break;
    default: break;
    }
    return mode == 5 ? 0 : ptr(&handle);
}
static __declspec(noinline) Word __fastcall open_a(Word* self, void*) {
    return open_impl(self, 0x7100);
}
static __declspec(noinline) Word __fastcall open_b(Word* self, void*) {
    return open_impl(self, 0x7500);
}
static Word close_impl(Word* self, Word stream, Word method) {
    check(self == source.data());
    event(3, 0x2d419, 0x4000, method, norm(stream));
    if (mode == 7) source[1] = ptr(second.data());
    return 0xdeadbeef;
}
static __declspec(noinline) Word __fastcall close_a(Word* self, void*, Word stream) {
    return close_impl(self, stream, 0x7104);
}
static __declspec(noinline) Word __fastcall close_b(Word* self, void*, Word stream) {
    return close_impl(self, stream, 0x7504);
}
static __declspec(noinline) Word __fastcall write_hook(Word stream, void*, Word text) {
    const Word site = code(_ReturnAddress()) - 5;
    check(site == 0x2d3f2 || site == 0x2d407);
    event(2, site, norm(stream), 0, norm(text));
    ++calls;
    if (mode == 2 && calls == 1) source[2] = 3;
    if (mode == 3 && calls == 2) source[2] = 1;
    if (mode == 6 && calls == 1) {
        source[0] = ptr(table_b.data());
        source[2] = 1;
    }
    return stream;
}
static void patch(Word site, const BYTE* bytes, BYTE* old) {
    BYTE* at = reinterpret_cast<BYTE*>(image + site);
    DWORD protection, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    if (old) std::memcpy(old, at, 5);
    std::memcpy(at, bytes, 5);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    check(VirtualProtect(at, 5, protection, &ignored) != 0);
}
static void hook(Word site, BYTE (&old)[5]) {
    const BYTE* at = reinterpret_cast<const BYTE*>(image + site);
    check(at[0] == 0xe8);
    Word displacement;
    std::memcpy(&displacement, at + 1, 4);
    check(image + site + 5 + displacement == image + 0x2db60);
    BYTE replacement[5] = {0xe8, 0, 0, 0, 0};
    displacement = ptr(reinterpret_cast<const void*>(write_hook)) - (image + site + 5);
    std::memcpy(replacement + 1, &displacement, 4);
    patch(site, replacement, old);
}
static Word next(Word& seed) {
    seed = seed * 1664525u + 1013904223u;
    return seed;
}
static void run(const std::array<Word, 7>& request) {
    mode = request[0];
    check(mode <= 8 && request[1] <= 5);
    Word seed = request[6];
    for (Object* object : {&source, &first, &second})
        for (Word& value : *object) value = next(seed);
    source[0] = ptr(mode == 8 ? table_b.data() : table_a.data());
    const Word targets[] = {0, ptr(first.data()), ptr(source.data()), ptr(first.data()) + 1,
        ptr(first.data()) + 3, ptr(source.data()) - 4};
    source[1] = targets[request[1]];
    source[2] = request[5];
    source[0x120 / 4] = request[2];
    source[0x124 / 4] = request[4];
    BYTE* text = reinterpret_cast<BYTE*>(source.data()) + 0x1c;
    const Word length = (request[6] >> 8) % 24;
    for (Word i = 0; i < length; ++i) text[i] = static_cast<BYTE>('a' + (request[6] + i) % 26);
    text[length] = 0;
    calls = event_count = 0;
    events = {};
    const auto call = reinterpret_cast<Entry>(image + 0x2d360);
    FpuState before{}, after{};
    const unsigned short control = 0x007f;
    __asm { fninit }
    __asm { fldcw control }
    __asm { fld1 }
    __asm { fnsave before }
    std::memset(before.st + 1, 0, 70);
    __asm { frstor before }
    const Word result = call(source.data(), request[3]);
    __asm { fnsave after }
    check((before.cw & 0xffff) == (after.cw & 0xffff));
    check((before.sw & 0xffff) == (after.sw & 0xffff));
    check((before.tw & 0xffff) == (after.tw & 0xffff));
    check(std::memcmp(before.st, after.st, sizeof(before.st)) == 0);
    const Word normalized = norm(result);
    check(std::fwrite(&normalized, 4, 1, stdout) == 1);
    for (Word i = 0; i < source.size(); ++i) {
        const Word value = i < 2 ? norm(source[i]) : source[i];
        check(std::fwrite(&value, 4, 1, stdout) == 1);
    }
    for (const Object* object : {&first, &second})
        check(std::fwrite(object->data(), 4, object->size(), stdout) == object->size());
    check(std::fwrite(&event_count, 4, 1, stdout) == 1);
    for (const auto& entry : events)
        check(std::fwrite(entry.data(), 4, entry.size(), stdout) == entry.size());
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = ptr(module);
    table_a = {ptr(reinterpret_cast<const void*>(open_a)), ptr(reinterpret_cast<const void*>(close_a))};
    table_b = {ptr(reinterpret_cast<const void*>(open_b)), ptr(reinterpret_cast<const void*>(close_b))};
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    BYTE old_first[5], old_repeat[5];
    hook(0x2d3f2, old_first);
    hook(0x2d407, old_repeat);
    std::array<Word, 7> request;
    while (true) {
        const size_t read = std::fread(request.data(), 4, request.size(), stdin);
        if (!read && std::feof(stdin)) break;
        check(read == request.size());
        run(request);
    }
    patch(0x2d407, old_repeat, nullptr);
    patch(0x2d3f2, old_first, nullptr);
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
