// ArealMap.dll +0x2db60, real CRT formatting and controlled formatter errors.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Entry = Word (__thiscall*)(Word*, const char*);
struct FpuState { Word cw, sw, tw, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuState) == 108 && sizeof(void*) == 4);
static Word image, mode, calls, expected_dest, expected_text, caught;
static Word stream[0x134 / 4];
static BYTE destination[0x400], source[0x400];
static char temporary[MAX_PATH];

static void checked(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "check failed at line %d, mode %u\n", line, mode);
        std::abort();
    }
}
#define check(ok) checked((ok), __LINE__)
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word next(Word& seed) { return seed = seed * 1664525u + 1013904223u; }
static Word normalized(Word p) {
    if (!p) return 0;
    if (p == ptr(stream)) return 0x4000;
    if (p == expected_dest) return 0x5000;
    if (p >= ptr(source) && p < ptr(source) + sizeof(source)) return 0x6000 + p - ptr(source);
    check(false);
    return 0;
}

static __declspec(noinline) int __cdecl formatter(void* dest, const char* format, const char* text) {
    ++calls;
    check(ptr(dest) == expected_dest && ptr(format) == image + 0x3ff2c && ptr(text) == expected_text);
    if (mode == 9) stream[2] = stream[2] ? 0 : 1;
    return mode == 5 ? 0 : mode == 6 ? 0x7fffffff : mode == 10 ? static_cast<int>(0x80000000u) : -1;
}

static int capture(EXCEPTION_POINTERS* pointers) {
    const auto* record = pointers->ExceptionRecord;
    check(record->ExceptionCode == 0xe06d7363 && record->ExceptionFlags == 1 && record->NumberParameters == 3);
    const auto* args = record->ExceptionInformation;
    check(args[0] == 0x19930520 && args[2] == image + 0x3a53c);
    const auto* object = reinterpret_cast<const BYTE*>(args[1]);
    check(*reinterpret_cast<const Word*>(object) == image + 0x39be0);
    check(*reinterpret_cast<const Word*>(object + 4) == 7);
    const auto* message = reinterpret_cast<const BYTE*>(image + 0x3ff68);
    size_t i = 0;
    for (; i < 255 && message[i]; ++i) check(object[8 + i] == message[i]);
    for (; i < 255; ++i) check(object[8 + i] == 0);
    caught = 1;
    return EXCEPTION_EXECUTE_HANDLER;
}

static Word invoke(Entry call, const char* text) {
    Word result = 0;
    __try { result = call(stream, text); }
    __except (capture(GetExceptionInformation())) { }
    return result;
}

static void patch(Word site, const BYTE* bytes, BYTE* old) {
    auto* at = reinterpret_cast<BYTE*>(image + site);
    DWORD protection, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    if (old) std::memcpy(old, at, 5);
    std::memcpy(at, bytes, 5);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    check(VirtualProtect(at, 5, protection, &ignored) != 0);
}

static void run(const Word (&request)[4]) {
    mode = request[0];
    const Word length = request[1], flag = request[2];
    Word seed = request[3];
    check(mode <= 10 && length <= 0x200);
    for (Word& value : stream) value = next(seed);
    for (BYTE& value : destination) value = static_cast<BYTE>(next(seed) >> 24);
    for (BYTE& value : source) value = static_cast<BYTE>((next(seed) % 255) + 1);
    source[length] = 0;
    using Open = void* (__cdecl*)(const char*, const char*);
    using Close = int (__cdecl*)(void*);
    using Handle = HANDLE (__cdecl*)(int);
    void* file = nullptr;
    if (mode < 5) {
        file = reinterpret_cast<Open>(image + 0x2e7dc)(temporary, mode == 4 ? "rb" : "w+b");
        check(file != nullptr);
    }
    if (mode == 4) { source[length + 1] = 1; source[length + 2] = 0; }
    const Word dest = mode < 5 ? ptr(file) : ptr(destination);
    const Word text = mode == 8 ? 0 : mode == 4 ? ptr(source) + length + 1 :
        mode == 1 ? ptr(source) + length :
        mode == 2 && length ? ptr(source) + 1 :
        mode == 3 ? ptr(source) + length / 2 : ptr(source);
    stream[1] = dest;
    stream[2] = flag;
    expected_dest = dest; expected_text = text;
    calls = caught = 0;
    const bool forced = mode >= 5;
    BYTE old[5]{};
    if (forced) {
        BYTE jump[5] = {0xe9, 0, 0, 0, 0};
        const Word displacement = ptr(reinterpret_cast<const void*>(formatter)) - (image + 0x2ec3f + 5);
        std::memcpy(jump + 1, &displacement, 4);
        patch(0x2ec3f, jump, old);
    }
    FpuState before{}, after{};
    const unsigned short control = 0x007f;
    __asm { fninit }
    __asm { fldcw control }
    __asm { fld1 }
    __asm { fnsave before }
    std::memset(before.st + 1, 0, 70);
    __asm { frstor before }
    const Word result = invoke(reinterpret_cast<Entry>(image + 0x2db60), reinterpret_cast<const char*>(text));
    __asm { fnsave after }
    if (!forced) {
        auto* file_words = static_cast<Word*>(file);
        if (mode == 4) {
            check((file_words[3] & 0x20) != 0);
        } else {
            using Flush = int (__cdecl*)(void*);
            check(reinterpret_cast<Flush>(image + 0x30fdd)(file) == 0);
            HANDLE handle = reinterpret_cast<Handle>(image + 0x351dc)(static_cast<int>(file_words[4]));
            check(handle != INVALID_HANDLE_VALUE && SetFilePointer(handle, 0, nullptr, FILE_BEGIN) == 0);
            DWORD bytes = 0;
            check(ReadFile(handle, destination, sizeof(destination), &bytes, nullptr) != 0);
            const size_t wanted = mode == 1 ? 0 :
                mode == 2 && length ? length - 1 : mode == 3 ? length - length / 2 : length;
            check(bytes == wanted);
        }
        check(reinterpret_cast<Close>(image + 0x2e67e)(file) == 0);
    }
    if (!caught) {
        check((before.cw & 0xffff) == (after.cw & 0xffff));
        check((before.sw & 0xffff) == (after.sw & 0xffff));
        check((before.tw & 0xffff) == (after.tw & 0xffff));
        check(std::memcmp(before.st, after.st, sizeof(before.st)) == 0);
        check(result == ptr(stream));
    }
    check(caught == static_cast<Word>((mode == 4 || (forced && mode >= 7)) && stream[2] != 0));
    check(calls == static_cast<Word>(forced));
    if (forced) patch(0x2ec3f, old, nullptr);
    const Word header[] = {caught, caught ? 0u : 0x4000u, calls};
    check(std::fwrite(header, sizeof(Word), 3, stdout) == 3);
    stream[1] = normalized(stream[1]);
    check(std::fwrite(stream, sizeof(Word), 0x134 / 4, stdout) == 0x134 / 4);
    check(std::fwrite(destination, 1, sizeof(destination), stdout) == sizeof(destination));
    check(std::fwrite(source, 1, sizeof(source), stdout) == sizeof(source));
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
    char directory[MAX_PATH];
    check(GetTempPathA(MAX_PATH, directory) != 0);
    check(GetTempFileNameA(directory, "fpi", 0, temporary) != 0);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    Word request[4];
    while (true) {
        const size_t count = std::fread(request, sizeof(Word), 4, stdin);
        if (!count && std::feof(stdin)) break;
        check(count == 4);
        run(request);
    }
    check(std::fflush(stdout) == 0);
    check(DeleteFileA(temporary) != 0);
    return FreeLibrary(module) ? 0 : 5;
}
