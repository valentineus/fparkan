// Compare ArealMap.dll +42d0, including allocator callbacks and C++ faults.
// Build with x86 MSVC, /std:c++17 /O2 /W4 /WX /MT /arch:IA32.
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
static constexpr Word Base = 0x10000000, Exception = 0x8000;
static constexpr Word Old = 0x11223344, New = 0x55667788, Guard = 0xa55a563c;
static const BYTE* image;
static Word* group;
static std::array<Word, 9> input;
static std::array<Word, 96> reply;
static Word event_count;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static void event(Word kind, Word site, Word arg) {
    check(event_count < 2);
    Word* out = reply.data() + 80 + event_count++ * 8;
    out[0] = kind; out[1] = site; out[2] = arg;
    std::memcpy(out + 3, group, 5 * sizeof(Word));
}
static __declspec(noinline) void __cdecl traced_delete(Word address) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    event(0, site, address);
    if (input[6] & 1) group[4] = input[4];
}
static __declspec(noinline) Word __cdecl traced_new(Word bytes) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    event(1, site, bytes);
    if (input[6] & 2) group[4] = input[5];
    return input[3] ? 0 : New;
}
struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch patch(Word site, Word target, Word replacement) {
    BYTE* at = const_cast<BYTE*>(image) + site;
    Patch saved{at, {}};
    std::memcpy(saved.old.data(), at, 5);
    Word relative;
    std::memcpy(&relative, at + 1, 4);
    check(at[0] == 0xe8 && ptr(at + 5) + relative == ptr(image) + target);
    DWORD protection, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    relative = replacement - ptr(at + 5);
    std::memcpy(at + 1, &relative, 4);
    check(VirtualProtect(at, 5, protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    return saved;
}
static void restore(const Patch& saved) {
    DWORD protection, ignored;
    check(VirtualProtect(saved.at, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    std::memcpy(saved.at, saved.old.data(), 5);
    check(VirtualProtect(saved.at, 5, protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), saved.at, 5) != 0);
}
static int capture(EXCEPTION_POINTERS* pointers) {
    const auto* rec = pointers->ExceptionRecord;
    check(rec->ExceptionCode == 0xe06d7363 && rec->ExceptionFlags == 1);
    check(rec->NumberParameters == 3 && rec->ExceptionInformation[0] == 0x19930520);
    check(rec->ExceptionInformation[2] == ptr(image) + 0x3a53c);
    const auto* object = reinterpret_cast<const BYTE*>(rec->ExceptionInformation[1]);
    check(*reinterpret_cast<const Word*>(object) == ptr(image) + 0x39be0);
    reply[0] = 1;
    const std::array<Word, 6> record = {
        rec->ExceptionCode, rec->ExceptionFlags, 3, 0x19930520, Exception, Base + 0x3a53c
    };
    std::memcpy(reply.data() + 7, record.data(), sizeof(record));
    std::memcpy(reply.data() + 13, object, 263);
    reply[13] = Base + 0x39be0;
    return EXCEPTION_EXECUTE_HANDLER;
}
// Keep SEH separate from objects with C++ destructors.
static Word invoke(Word* object, Word size) {
    using Grow = Word (__thiscall*)(Word*, Word);
    const auto grow = reinterpret_cast<Grow>(const_cast<BYTE*>(image) + 0x42d0);
    __try {
        return grow(object, size);
    } __except (capture(GetExceptionInformation())) {
        return 0;
    }
}
static void run() {
    const Patch del = patch(0x42e2, 0x2e1ce, ptr(reinterpret_cast<const void*>(traced_delete)));
    const Patch alloc = patch(0x433d, 0x2e244, ptr(reinterpret_cast<const void*>(traced_new)));
    while (true) {
        const size_t n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (n == 0 && std::feof(stdin)) break;
        check(n == sizeof(input));
        reply.fill(0); event_count = 0;
        std::array<Word, 7> storage = {
            Guard, 0xabcdef01, input[7], input[8], input[2] ? Old : 0, input[0], Guard
        };
        group = storage.data() + 1;
        reply[1] = invoke(group, input[1]);
        check(storage[0] == Guard && storage[6] == Guard);
        std::memcpy(reply.data() + 2, group, 5 * sizeof(Word));
        reply[79] = event_count;
        check(std::fwrite(reply.data(), sizeof(Word), reply.size(), stdout) == reply.size());
    }
    restore(alloc); restore(del);
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<const BYTE*>(module);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    run();
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
