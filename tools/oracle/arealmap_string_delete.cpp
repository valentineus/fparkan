// ArealMap.dll RVA 0x3510. Build from an x86 MSVC tools prompt.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\arealmap_string_delete.cpp /Fo:target\oracle\arealmap-string-delete.obj /Fe:target\oracle\arealmap-string-delete.exe
// Run from the GOG directory with the absolute ArealMap.dll path.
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
using Delete = Word (__thiscall*)(Word*, Word);
static_assert(sizeof(void*) == 4);
static Word image, event_count;
static std::array<Word, 10> rows;
static std::array<std::array<Word, 4>, 3> data;
struct Event { Word site, address; std::array<Word, 10> words; };
static std::array<Event, 4> events;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalize(Word value) {
    if (value == image + 0x39be8) return 0x10000000 + 0x39be8;
    if (value >= ptr(rows.data()) && value - ptr(rows.data()) < sizeof(rows))
        return 0x4000 + value - ptr(rows.data());
    for (Word i = 0; i < data.size(); ++i) {
        if (value >= ptr(data[i].data()) && value - ptr(data[i].data()) < sizeof(data[i]))
            return 0x8000 + i * 16 + value - ptr(data[i].data());
    }
    return value;
}
static __declspec(noinline) void __cdecl trace_delete(void* address) {
    check(event_count < events.size());
    auto& event = events[event_count++];
    event.site = ptr(_ReturnAddress()) - image - 5;
    event.address = normalize(ptr(address));
    for (Word i = 0; i < rows.size(); ++i) event.words[i] = normalize(rows[i]);
    // Retain the backing storage for the snapshots after each delete call.
}
static void word(Word value) { check(std::fwrite(&value, sizeof(value), 1, stdout) == 1); }

static void run() {
    auto* const entry = reinterpret_cast<BYTE*>(image + 0x2e1ce);
    constexpr std::array<BYTE, 9> expected = {0xff,0x74,0x24,0x04,0xe8,0x18,0x06,0x00,0x00};
    check(std::memcmp(entry, expected.data(), expected.size()) == 0);
    std::array<BYTE, 5> saved;
    std::memcpy(saved.data(), entry, saved.size());
    DWORD protection, ignored;
    check(VirtualProtect(entry, saved.size(), PAGE_EXECUTE_READWRITE, &protection) != 0);
    entry[0] = 0xe9;
    const Word delta = ptr(reinterpret_cast<const void*>(trace_delete)) - ptr(entry + 5);
    std::memcpy(entry + 1, &delta, 4);
    check(VirtualProtect(entry, saved.size(), protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), entry, saved.size()) != 0);
    const auto destroy = reinterpret_cast<Delete>(image + 0x3510);
    constexpr std::array<Word, 12> flags = {
        0,1,2,3,0x100,0x101,0x102,0x103,0xfffffffc,0xfffffffd,0xfffffffe,0xffffffff
    };
    constexpr std::array<Word, 6> shapes = {0,1,2,3,0x80000001,0xffffffff};
    for (Word flag : flags) {
        for (Word shape : shapes) {
            rows[0] = shape;
            for (Word i = 0; i < 3; ++i) {
                rows[1 + i * 3] = 0x12345678;
                rows[2 + i * 3] = 10 + i;
                rows[3 + i * 3] = i ? ptr(data[i].data()) : 0;
            }
            event_count = 0;
            Word* const object = rows.data() + 1 + ((flag & 2) ? 0 : (shape % 3) * 3);
            const Word result = destroy(object, flag);
            word(flag); word(shape); word(normalize(result));
            for (Word value : rows) word(normalize(value));
            word(event_count);
            for (Word i = 0; i < event_count; ++i) {
                word(events[i].site); word(events[i].address);
                for (Word value : events[i].words) word(value);
            }
        }
    }
    check(VirtualProtect(entry, saved.size(), PAGE_EXECUTE_READWRITE, &protection) != 0);
    std::memcpy(entry, saved.data(), saved.size());
    check(VirtualProtect(entry, saved.size(), protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), entry, saved.size()) != 0);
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
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    run();
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
