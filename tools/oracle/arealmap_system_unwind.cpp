// Native x86 allocation-failure oracle for ArealMap.dll RVA 0x1cfb0.
// Build in an x86 MSVC tools prompt
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\arealmap_system_unwind.cpp /Fo:target\tmp\arealmap-system-unwind.obj /Fe:target\tmp\arealmap-system-unwind.exe
// Run in the GOG directory with the absolute ArealMap.dll path as argument.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <intrin.h>

using Word = std::uint32_t;
using Allocate = void* (__cdecl*)(Word);
using Free = void (__cdecl*)(void*);
using Construct = Word (__thiscall*)(Word*, Word);
static_assert(sizeof(void*) == 4);
static constexpr Word Base = 0x10000000;
static Word image, failure, count, event_count;
static Allocate original_new;
static Free original_delete;
struct Allocation { Word address, size; };
struct Event { Word kind, site, id, size; };
static std::array<Allocation, 512> allocations;
static std::array<Event, 1024> events;
static std::array<BYTE, 263> exception_bytes;
static std::array<Word, 6> exception_record;

static LONG CALLBACK diagnostic(EXCEPTION_POINTERS* pointers) {
    const auto* record = pointers->ExceptionRecord;
    if (record->ExceptionCode != 0xe06d7363) {
        std::fprintf(stderr, "fault %08lx at %p image %08x failure %u count %u eip %08lx esp %08lx\n",
            record->ExceptionCode, record->ExceptionAddress, image, failure, count,
            pointers->ContextRecord->Eip, pointers->ContextRecord->Esp);
        std::fflush(stderr);
    }
    return EXCEPTION_CONTINUE_SEARCH;
}

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool condition, int line) {
    if (!condition) { std::fprintf(stderr, "System unwind oracle failed at %d\n", line); std::abort(); }
}
#define CHECK(x) check((x), __LINE__)
static void event(Word kind, Word site, Word id, Word size) {
    CHECK(event_count < events.size());
    events[event_count++] = {kind, site, id, size};
}

static __declspec(noinline) void* __cdecl traced_new(Word size) {
    const Word site = ptr(_ReturnAddress()) - image - 5;
    CHECK(count < allocations.size());
    const Word id = count++;
    event(1, site, id, size);
    allocations[id] = {0, size};
    if (id == failure) return nullptr;
    void* const result = original_new(size);
    CHECK(result);
    std::memset(result, 0xcc, size);
    allocations[id].address = ptr(result);
    return result;
}

static __declspec(noinline) void __cdecl traced_delete(void* address) {
    const Word site = ptr(_ReturnAddress()) - image - 5;
    Word id = count;
    while (id && allocations[id - 1].address != ptr(address)) --id;
    CHECK(id);
    --id;
    event(0, site, id, 0);
    original_delete(address);
    allocations[id].address = 0;
}

struct Patch {
    BYTE* entry;
    BYTE length;
    std::array<BYTE, 9> saved;
    BYTE* trampoline;
};

static Patch hook(Word rva, BYTE length, const BYTE* expected, BYTE prefix, Word replacement, bool relocate_call = false) {
    auto* const entry = reinterpret_cast<BYTE*>(image + rva);
    CHECK(length <= 9 && prefix <= length && std::memcmp(entry, expected, prefix) == 0);
    auto* const trampoline = static_cast<BYTE*>(VirtualAlloc(nullptr, 32, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE));
    CHECK(trampoline);
    std::memcpy(trampoline, entry, prefix);
    if (relocate_call) {
        CHECK(prefix == 9 && entry[4] == 0xe8);
        std::int32_t old_delta;
        std::memcpy(&old_delta, entry + 5, 4);
        const Word target = ptr(entry + 9) + old_delta;
        const Word delta = target - ptr(trampoline + 9);
        std::memcpy(trampoline + 5, &delta, 4);
    }
    trampoline[prefix] = 0xe9;
    const Word back = ptr(entry + prefix) - ptr(trampoline + prefix + 5);
    std::memcpy(trampoline + prefix + 1, &back, 4);
    Patch result{entry, length, {}, trampoline};
    std::memcpy(result.saved.data(), entry, length);
    DWORD protection, ignored;
    CHECK(VirtualProtect(entry, length, PAGE_EXECUTE_READWRITE, &protection));
    entry[0] = 0xe9;
    const Word delta = replacement - ptr(entry + 5);
    std::memcpy(entry + 1, &delta, 4);
    for (BYTE i = 5; i < length; ++i) entry[i] = 0x90;
    CHECK(VirtualProtect(entry, length, protection, &ignored));
    CHECK(FlushInstructionCache(GetCurrentProcess(), entry, length));
    CHECK(FlushInstructionCache(GetCurrentProcess(), trampoline, prefix + 5));
    return result;
}

static void restore(const Patch& patch) {
    DWORD protection, ignored;
    CHECK(VirtualProtect(patch.entry, patch.length, PAGE_EXECUTE_READWRITE, &protection));
    std::memcpy(patch.entry, patch.saved.data(), patch.length);
    CHECK(VirtualProtect(patch.entry, patch.length, protection, &ignored));
    CHECK(FlushInstructionCache(GetCurrentProcess(), patch.entry, patch.length));
    CHECK(VirtualFree(patch.trampoline, 0, MEM_RELEASE));
}

static int capture(EXCEPTION_POINTERS* pointers) {
    const auto* record = pointers->ExceptionRecord;
    if (record->ExceptionCode != 0xe06d7363 || record->NumberParameters != 3) return EXCEPTION_CONTINUE_SEARCH;
    CHECK(record->ExceptionFlags == 1 && record->ExceptionInformation[0] == 0x19930520);
    CHECK(record->ExceptionInformation[2] == image + 0x3a53c);
    CHECK(*reinterpret_cast<const Word*>(record->ExceptionInformation[1]) == image + 0x39be0);
    exception_record = {record->ExceptionCode, record->ExceptionFlags, 3, 0x19930520, 0x8000, Base + 0x3a53c};
    std::memcpy(exception_bytes.data(), reinterpret_cast<const void*>(record->ExceptionInformation[1]), exception_bytes.size());
    const Word table = Base + 0x39be0;
    std::memcpy(exception_bytes.data(), &table, 4);
    return EXCEPTION_EXECUTE_HANDLER;
}

// Keep SEH outside functions with C++ objects requiring unwinding.
static bool construct_failed(Word* owner) {
    const auto construct = reinterpret_cast<Construct>(image + 0x1cfb0);
    __try {
        construct(owner, 0x1234);
        return false;
    } __except (capture(GetExceptionInformation())) {
        return true;
    }
}

static Word normalize(Word value) {
    if (value >= image && value < image + 0x50000) return Base + value - image;
    for (Word i = count; i != 0; --i) {
        const auto& a = allocations[i - 1];
        if (a.address && value >= a.address && value - a.address < a.size) {
            CHECK(value - a.address < 0x10000);
            return 0x80000000 | ((i - 1) << 16) | (value - a.address);
        }
    }
    return value;
}

static void run() {
    constexpr BYTE new_code[] = {0x6a,0x01,0xff,0x74,0x24,0x08};
    constexpr BYTE delete_code[] = {0xff,0x74,0x24,0x04,0xe8,0x18,0x06,0x00,0x00};
    const auto new_patch = hook(0x2e244, 6, new_code, 6, ptr(reinterpret_cast<const void*>(traced_new)));
    const auto delete_patch = hook(0x2e1ce, 9, delete_code, 9, ptr(reinterpret_cast<const void*>(traced_delete)), true);
    original_new = reinterpret_cast<Allocate>(new_patch.trampoline);
    original_delete = reinterpret_cast<Free>(delete_patch.trampoline);
    auto* const counters = reinterpret_cast<Word*>(image + 0x42d88);
    const std::array<Word, 3> before = {counters[0], counters[1], counters[2]};
    for (failure = 0; failure < 182; ++failure) {
        count = event_count = 0;
        exception_bytes.fill(0);
        exception_record.fill(0);
        for (Word i = 0; i < 3; ++i) counters[i] = before[i];
        std::array<Word, 0x2ac / 4> owner;
        owner.fill(0xcccccccc);
        owner[0x1c / 4] = owner[0x20 / 4] = 0;
        CHECK(construct_failed(owner.data()));
        CHECK(count == failure + 1);
        std::printf("F %08x", failure);
        for (Word value : exception_record) std::printf(" %08x", value);
        for (Word value : owner) std::printf(" %08x", normalize(value));
        for (Word i = 0; i < 3; ++i) std::printf(" %08x", counters[i]);
        std::puts("");
        std::printf("X");
        for (BYTE value : exception_bytes) std::printf(" %02x", value);
        std::puts("");
        for (Word i = 0; i < event_count; ++i) {
            const auto& e = events[i];
            std::printf("E %08x %08x %08x %08x\n", e.kind, e.site, e.id, e.size);
        }
        std::puts("END");
        for (Word i = 0; i < count; ++i) {
            CHECK(allocations[i].address == 0);
        }
    }
    restore(delete_patch);
    restore(new_patch);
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
    AddVectoredExceptionHandler(1, diagnostic);
    run();
    return FreeLibrary(module) ? 0 : 5;
}
