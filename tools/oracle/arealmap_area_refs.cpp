// ArealMap's eight-byte area-reference arrays. Run against the verified GOG DLL.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <intrin.h>
#include <fcntl.h>
#include <io.h>
#include <vector>

using Word = std::uint32_t;
using Pair = std::array<Word, 2>;
using Resize = Word (__thiscall*)(Word*, Word);
using Insert = Word (__thiscall*)(Word*, const Pair*, Word, Word);
using Build = Word (__fastcall*)(Word*, Word, const Pair*);
using New = void* (__cdecl*)(Word);
using Delete = void (__cdecl*)(void*);
static_assert(sizeof(void*) == 4 && sizeof(Pair) == 8);

static const BYTE* image;
static Word* group;
static void* staged;
static Word staged_bytes;
static std::vector<Word> events;
static Word event_count;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok, unsigned line) {
    if (!ok) { std::fprintf(stderr, "check at %u\n", line); std::abort(); }
}
#define CHECK(ok) check((ok), __LINE__)

static void append_data(std::vector<Word>& out, const void* data, Word words) {
    const auto* p = static_cast<const BYTE*>(data);
    for (Word i = 0; i < words; ++i) {
        Word value;
        std::memcpy(&value, p + i * 4, 4);
        out.push_back(value);
    }
}

static void append_group(std::vector<Word>& out) {
    CHECK(group && group[2] <= 128);
    out.insert(out.end(), {group[1], group[2], group[4], Word(group[3] != 0)});
    if (group[3]) append_data(out, reinterpret_cast<void*>(group[3]), group[2] * 2);
}

static void record_event(Word kind, Word site, Word amount) {
    CHECK(group);
    ++event_count;
    events.insert(events.end(), {kind, site, amount});
    append_group(events);
    const bool separate = staged && ptr(staged) != group[3];
    events.push_back(Word(separate));
    if (separate) {
        events.push_back(staged_bytes / 8);
        append_data(events, staged, staged_bytes / 4);
    }
}

static __declspec(noinline) void* __cdecl observe_new(Word size) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    record_event(1, site, size);
    void* result = reinterpret_cast<New>(const_cast<BYTE*>(image) + 0x2e244)(size);
    CHECK(result);
    staged = result;
    staged_bytes = size;
    return result;
}

static __declspec(noinline) void __cdecl observe_delete(void* data) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    record_event(2, site, 0);
    reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x2e1ce)(data);
    if (staged == data) { staged = nullptr; staged_bytes = 0; }
}

struct Patch { Word site; std::array<BYTE, 5> original; };
static Patch patch(Word site, Word target, Word replacement) {
    auto* p = const_cast<BYTE*>(image) + site;
    Patch result{site, {}};
    std::memcpy(result.original.data(), p, 5);
    std::int32_t relative;
    std::memcpy(&relative, p + 1, 4);
    CHECK(p[0] == 0xe8 && ptr(p + 5) + relative == ptr(image) + target);
    DWORD protect;
    CHECK(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protect));
    relative = replacement - ptr(p + 5);
    std::memcpy(p + 1, &relative, 4);
    CHECK(VirtualProtect(p, 5, protect, &protect));
    CHECK(FlushInstructionCache(GetCurrentProcess(), p, 5));
    return result;
}

static void restore(const Patch& saved) {
    auto* p = const_cast<BYTE*>(image) + saved.site;
    DWORD protect;
    CHECK(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protect));
    std::memcpy(p, saved.original.data(), 5);
    CHECK(VirtualProtect(p, 5, protect, &protect));
    CHECK(FlushInstructionCache(GetCurrentProcess(), p, 5));
}

static void report(Word operation, Word result, const Pair* source) {
    std::vector<Word> out{operation, Word(source && result == ptr(source)),
                          source && result == ptr(source) ? 0u : result};
    append_group(out);
    out.push_back(event_count);
    out.insert(out.end(), events.begin(), events.end());
    CHECK(std::fwrite(out.data(), 4, out.size(), stdout) == out.size());
    events.clear();
    event_count = 0;
}

static void run() {
    const auto resize = reinterpret_cast<Resize>(const_cast<BYTE*>(image) + 0x4990);
    const auto grow = reinterpret_cast<Resize>(const_cast<BYTE*>(image) + 0x28140);
    const auto insert = reinterpret_cast<Insert>(const_cast<BYTE*>(image) + 0x28190);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2ae50);
    const auto* table = reinterpret_cast<const Word*>(image + 0x39ae4);
    CHECK(table[2] == ptr(image) + 0x28140 && table[3] == ptr(image) + 0x4990 &&
          table[4] == ptr(image) + 0x28190);
    Word descriptor[] = {ptr(table), 0, 0, 0, 16};
    group = descriptor;
    std::array<Pair, 16> source{};
    for (Word i = 0; i < source.size(); ++i) source[i] = {0xfff0u | i, 0x12340000u + i};
    const std::array<Patch, 4> patches = {
        patch(0x2ae91, 0x2e244, ptr(&observe_new)),
        patch(0x2af79, 0x2e244, ptr(&observe_new)),
        patch(0x28152, 0x2e1ce, ptr(&observe_delete)),
        patch(0x2b03a, 0x2e1ce, ptr(&observe_delete)),
    };
    report(0, resize(group, 0), nullptr);
    report(1, resize(group, 3), nullptr);
    report(2, insert(group, source.data(), 2, UINT32_MAX), source.data());
    report(3, insert(group, source.data() + 2, 2, 1), source.data() + 2);
    report(4, insert(group, nullptr, 0, 0), nullptr);
    report(5, insert(group, nullptr, 1, 3), nullptr);
    report(6, insert(group, source.data(), 14, 2), source.data());
    report(7, resize(group, 1), nullptr);
    report(8, grow(group, 4), nullptr);
    report(9, resize(group, 21), nullptr);
    report(10, insert(group, source.data(), 0, UINT32_MAX), source.data());
    report(11, resize(group, 0xfffffff0), nullptr);
    report(12, grow(group, 0xfffffff0), nullptr);
    CHECK(!group[3]);
    for (const auto& saved : patches) restore(saved);
    Word slot = 0;
    CHECK(build(&slot, 3, source.data()) == slot + 24 && slot);
    const auto* pairs = reinterpret_cast<const Pair*>(slot);
    for (unsigned i = 0; i < 3; ++i) CHECK(pairs[i] == source[0]);
    reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x2e1ce)(reinterpret_cast<void*>(slot));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea,
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<const BYTE*>(module);
    if (_setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    run();
    return FreeLibrary(module) ? 0 : 6;
}
