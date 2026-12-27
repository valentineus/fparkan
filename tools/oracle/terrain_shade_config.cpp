// x86 oracle for Terrain.dll +38450. Redirect only the file boundary and
// diagnostic sink. The parser, CRT conversions and defaults run in the DLL.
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
struct Header { Word size, open_error, errno_value, doserrno_value; };
struct Output {
    std::array<BYTE, 184> settings;
    Word errno_value, doserrno_value, opens, reads, closes, diagnostics;
    std::array<Word, 128> events;
};
static_assert(sizeof(Header) == 16 && sizeof(Output) == 720);
static BYTE* image;
static Header header;
static Output output;
static std::array<BYTE, 4096> input;
static size_t position;
static bool ended;
static bool real_file;

static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }
static void check(bool condition) { if (!condition) std::abort(); }
static Word* cell(Word rva) { return reinterpret_cast<Word*>(image + rva); }

__declspec(noinline) static void* __cdecl open_file(const char* name, const char* mode) {
    check(ptr(_ReturnAddress()) == ptr(image + 0x38480));
    check(std::strcmp(name, "shade.cfg") == 0 && std::strcmp(mode, "rt") == 0);
    ++output.opens;
    if (real_file) {
        using Open = void* (__cdecl *)(const char*, const char*);
        return reinterpret_cast<Open>(image + 0x58b11)(name, mode);
    }
    if (header.open_error) {
        using Map = Word (__cdecl *)(Word);
        reinterpret_cast<Map>(image + 0x6004f)(header.open_error);
        return nullptr;
    }
    return image; // The file is only passed to our read/close boundaries.
}

static int raw() {
    if (ended || position == header.size) return -1;
    const int byte = input[position++];
    if (byte == 0x1a) { ended = true; return -1; }
    return byte;
}

__declspec(noinline) static char* __cdecl read_line(char* dst, int capacity, void* file) {
    const Word site = ptr(_ReturnAddress());
    check(site == ptr(image + 0x384a1) || site == ptr(image + 0x385fa));
    check(capacity == 200);
    ++output.reads;
    if (real_file) {
        using Gets = char* (__cdecl *)(char*, int, void*);
        return reinterpret_cast<Gets>(image + 0x58a9a)(dst, capacity, file);
    }
    int count = 0;
    while (count != capacity - 1) {
        int byte = raw();
        if (byte < 0) break;
        if (byte == '\r') {
            const size_t saved = position;
            const int next = raw();
            if (next == '\n') byte = '\n';
            else { position = saved; ended = false; }
        }
        dst[count++] = static_cast<char>(byte);
        if (byte == '\n') break;
    }
    if (count == 0) return nullptr;
    dst[count] = 0;
    return dst;
}

__declspec(noinline) static int __cdecl close_file(void* file) {
    check(ptr(_ReturnAddress()) == ptr(image + 0x38613));
    ++output.closes;
    if (real_file) {
        using Close = int (__cdecl *)(void*);
        return reinterpret_cast<Close>(image + 0x58a10)(file);
    }
    check(file == image);
    return 0;
}

__declspec(noinline) static void __fastcall diagnostic(Word, Word, Word) {
    const Word site = ptr(_ReturnAddress()) - ptr(image);
    Word event = 0;
    if (site == 0x3856c) event = 2;
    else if (site == 0x3859a) event = 1;
    else if (site == 0x385e6) event = 3;
    else check(false);
    check(output.diagnostics < output.events.size() - 2);
    output.events[output.diagnostics++] = event;
}

// A CRT boundary can also report a game-interface error. Do not display a
// modal window in the fixture. Record it so the comparison fails.
__declspec(noinline) static void __stdcall process_error(const char* message) {
    ++output.events[126];
    std::fprintf(stderr, "Terrain oracle process error: %s\n", message);
}

static void redirect_entry(Word rva, const void* replacement) {
    BYTE* entry = image + rva;
    DWORD old, ignored;
    check(VirtualProtect(entry, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    const Word displacement = ptr(replacement) - ptr(entry + 5);
    entry[0] = 0xe9;
    std::memcpy(entry + 1, &displacement, 4);
    check(FlushInstructionCache(GetCurrentProcess(), entry, 5) != 0);
    check(VirtualProtect(entry, 5, old, &ignored) != 0);
}

static void redirect(Word site, Word target, const void* replacement) {
    BYTE* call = image + site;
    check(call[0] == 0xe8);
    Word displacement;
    std::memcpy(&displacement, call + 1, 4);
    check(ptr(call + 5) + displacement == ptr(image + target));
    displacement = ptr(replacement) - ptr(call + 5);
    DWORD old, ignored;
    check(VirtualProtect(call, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(call + 1, &displacement, 4);
    check(FlushInstructionCache(GetCurrentProcess(), call, 5) != 0);
    check(VirtualProtect(call, 5, old, &ignored) != 0);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--global") != 0) &&
        (argc != 4 || std::wcscmp(argv[2], L"--real") != 0)) return 2;
    const bool global = argc == 3 && std::wcscmp(argv[2], L"--global") == 0;
    real_file = argc == 4 && std::wcscmp(argv[2], L"--real") == 0;
    constexpr std::array<BYTE, 32> sha = {
        0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,
        0x96,0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad};
    // The float scanner requires the DLL's CRT startup and imports.
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 499712, sha, absolute);
    if (!file) return 3;
    image = reinterpret_cast<BYTE*>(
        LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH));
    if (!image) { CloseHandle(file); return 3; }
    using Init = void (__cdecl *)();
    reinterpret_cast<Init>(image + 0x37f60)();
    redirect(0x3847b, 0x58b11, reinterpret_cast<const void*>(open_file));
    redirect(0x3849c, 0x58a9a, reinterpret_cast<const void*>(read_line));
    redirect(0x385f5, 0x58a9a, reinterpret_cast<const void*>(read_line));
    redirect(0x3860e, 0x58a10, reinterpret_cast<const void*>(close_file));
    redirect(0x38567, 0x4fe60, reinterpret_cast<const void*>(diagnostic));
    redirect(0x38595, 0x4fe60, reinterpret_cast<const void*>(diagnostic));
    redirect(0x385e1, 0x4fe60, reinterpret_cast<const void*>(diagnostic));
    redirect_entry(0x54830, reinterpret_cast<const void*>(process_error));
    // DLL startup itself may read shade.cfg. Only the isolated fixture
    // changes its directory, after the module has attached and hooks are set.
    if (real_file) check(SetCurrentDirectoryW(argv[3]) != 0);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    using Load = void* (__fastcall *)(void*, void*);
    auto load = reinterpret_cast<Load>(image + 0x38450);
    using Initialize = void* (__cdecl *)();
    auto initialize = reinterpret_cast<Initialize>(image + 0x383d0);
    for (;;) {
        const size_t count = std::fread(&header, 1, sizeof(header), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(header) || header.size > input.size()) return 4;
        if (std::fread(input.data(), 1, input.size(), stdin) != input.size()) return 5;
        output = {};
        position = 0;
        ended = false;
        *cell(0x73b9c) = header.errno_value;
        *cell(0x73ba0) = header.doserrno_value;
        std::array<BYTE, 184> settings;
        settings.fill(0xa5);
        BYTE* destination = global ? image + 0x72c30 : settings.data();
        std::memset(destination, 0xa5, settings.size());
        void* result = global ? initialize() : load(destination, nullptr);
        check(result == destination);
        Word table;
        std::memcpy(&table, destination, sizeof(table));
        check(table == ptr(image + 0x656f0));
        output.events.back() = 0x10072c30; // Normalized EAX of the supplied object.
        if (global) std::memcpy(settings.data(), destination, settings.size());
        const Word vtable = 0x100656f0;
        std::memcpy(settings.data(), &vtable, 4);
        output.settings = settings;
        output.errno_value = *cell(0x73b9c);
        output.doserrno_value = *cell(0x73ba0);
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 6;
    }
    const bool freed = FreeLibrary(reinterpret_cast<HMODULE>(image)) != 0;
    CloseHandle(file);
    return freed ? 0 : 7;
}
