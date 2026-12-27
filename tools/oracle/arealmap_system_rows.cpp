// Native x86 comparisons for ArealMap's system row arrays.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>
#include <intrin.h>

using Word = std::uint32_t;
using Row = std::array<Word, 5>;
static_assert(sizeof(void*) == 4 && sizeof(Row) == 20);
static constexpr Word ImageBase = 0x10000000;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check_at(bool ok, int line) {
    if (!ok) {
        std::fprintf(stderr, "system rows failed at line %d\n", line);
        std::abort();
    }
}
#define check(ok) check_at((ok), __LINE__)

static bool read_words(void* dest, size_t size) {
    const size_t n = std::fread(dest, 1, size, stdin);
    if (n == 0 && std::feof(stdin)) return false;
    check(n == size);
    return true;
}
static void write_words(const void* src, size_t size) {
    check(std::fwrite(src, 1, size, stdout) == size);
}

struct TraceEvent { Word kind, value, site; };
static const BYTE* active_image;
static std::array<TraceEvent, 32> trace;
static std::array<Word, 32> addresses;
static std::array<bool, 32> allocated;
static Word trace_count, address_count;

static void trace_event(Word kind, Word value, Word site) {
    check(trace_count < trace.size());
    trace[trace_count++] = {kind, value, site};
}

static __declspec(noinline) Word __cdecl traced_new(Word bytes) {
    using New = Word (__cdecl*)(Word);
    const Word site = ptr(_ReturnAddress()) - ptr(active_image) - 5;
    trace_event(1, bytes, site);
    const Word address = reinterpret_cast<New>(const_cast<BYTE*>(active_image) + 0x2e244)(bytes);
    check(address && address_count < addresses.size());
    std::memset(reinterpret_cast<void*>(address), 0xcc, bytes);
    addresses[address_count] = address;
    allocated[address_count++] = true;
    return address;
}

static __declspec(noinline) void __cdecl traced_delete(Word address) {
    using Delete = void (__cdecl*)(Word);
    const Word site = ptr(_ReturnAddress()) - ptr(active_image) - 5;
    Word index = address_count;
    while (index && (!allocated[index - 1] || addresses[index - 1] != address)) --index;
    check(index != 0);
    --index;
    trace_event(0, index, site);
    allocated[index] = false;
    reinterpret_cast<Delete>(const_cast<BYTE*>(active_image) + 0x2e1ce)(address);
}

struct CallPatch { Word site; std::array<BYTE, 5> saved; };
static CallPatch patch_call(const BYTE* image, Word site, Word target, Word replacement) {
    auto* p = const_cast<BYTE*>(image) + site;
    CallPatch patch{site, {}};
    std::memcpy(patch.saved.data(), p, 5);
    std::int32_t relative;
    std::memcpy(&relative, p + 1, 4);
    check(p[0] == 0xe8 && ptr(p + 5) + relative == ptr(image) + target);
    DWORD protection, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    relative = replacement - ptr(p + 5);
    std::memcpy(p + 1, &relative, 4);
    check(VirtualProtect(p, 5, protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
    return patch;
}

static void restore_call(const BYTE* image, const CallPatch& patch) {
    auto* p = const_cast<BYTE*>(image) + patch.site;
    DWORD protection, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    std::memcpy(p, patch.saved.data(), 5);
    check(VirtualProtect(p, 5, protection, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
}

static void grow_cases(const BYTE* image) {
    using Construct = Word (__fastcall*)(Word*);
    using Grow = Word (__thiscall*)(Word*, Word);
    using Delete = Word (__thiscall*)(Word*, Word);
    using Allocate = Word (__cdecl*)(Word);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2c890);
    const auto grow = reinterpret_cast<Grow>(const_cast<BYTE*>(image) + 0x54a0);
    const auto destroy = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x5400);
    const auto allocate = reinterpret_cast<Allocate>(const_cast<BYTE*>(image) + 0x2e244);
    std::array<Word, 4> input{};
    while (read_words(input.data(), sizeof(input))) {
        const auto [size, step, old, seed] = input;
        check(old <= 1);
        const Word cap = step + size;
        check(static_cast<std::int32_t>(cap) <= 64);
        Row row{};
        check(construct(row.data()) == ptr(row.data()));
        row[1] = seed;
        row[2] = seed ^ 0xa5a55a5a;
        row[4] = step;
        if (old) {
            row[3] = allocate(16);
            check(row[3] != 0);
        }
        const Word eax = grow(row.data(), size);
        check(row[0] == ptr(image + 0x392dc));
        const Word normalized_eax = row[3] && eax == row[3] ? 0xfedcba98 : eax;
        const std::array<Word, 6> result = {
            normalized_eax, ImageBase + 0x392dc, row[1], row[2], row[3] != 0, row[4]
        };
        write_words(result.data(), sizeof(result));
        check(destroy(row.data(), 0) == ptr(row.data()));
        check(row[1] == 0 && row[2] == 0 && row[3] == 0 && row[4] == step);
    }
}

static void array_cases(const BYTE* image) {
    using Construct = Word (__fastcall*)(Word*);
    using Grow = Word (__thiscall*)(Word*, Word);
    using Build = Word (__fastcall*)(Word*, Word, Word*);
    using Replace = Word (__thiscall*)(Word*, Word);
    using Delete = Word (__thiscall*)(Word*, Word);
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2c890);
    const auto grow = reinterpret_cast<Grow>(const_cast<BYTE*>(image) + 0x54a0);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2c0a0);
    const auto replace = reinterpret_cast<Replace>(const_cast<BYTE*>(image) + 0x2bc10);
    const auto destroy = reinterpret_cast<Delete>(const_cast<BYTE*>(image) + 0x5400);
    active_image = image;
    const std::array<CallPatch, 4> patches = {
        patch_call(image, 0x2c0fa, 0x2e244, ptr(reinterpret_cast<const void*>(traced_new))),
        patch_call(image, 0x5509, 0x2e244, ptr(reinterpret_cast<const void*>(traced_new))),
        patch_call(image, 0x5481, 0x2e1ce, ptr(reinterpret_cast<const void*>(traced_delete))),
        patch_call(image, 0x5428, 0x2e1ce, ptr(reinterpret_cast<const void*>(traced_delete)))
    };
    std::array<Word, 8> input{};
    while (read_words(input.data(), sizeof(input))) {
        trace_count = address_count = 0;
        const auto [op, count, step, old, source_present, size, source_step, seed] = input;
        check(op <= 1 && old <= 1 && source_present <= 1);
        check(static_cast<std::int32_t>(size) <= 8);
        check(static_cast<std::int32_t>(size) <= 0 || source_step <= 8);
        const Word capacity = op ? step + count : count;
        check(static_cast<std::int32_t>(capacity) >= -8 && static_cast<std::int32_t>(capacity) <= 8);
        check(op ? source_present == 0 : old == 0);

        Row source{};
        std::array<Word, 32> data{};
        for (Word i = 0; i < data.size(); ++i) data[i] = seed ^ i;
        check(construct(source.data()) == ptr(source.data()));
        source[1] = size;
        source[2] = seed ^ 0x12345678;
        source[3] = ptr(data.data());
        source[4] = source_step;
        const Row source_before = source;
        const auto data_before = data;

        Word slot = 0;
        Row group{ptr(image + 0x39ba8), seed, seed ^ 0x55aa55aa, 0, step};
        if (op && old) {
            check(build(&slot, 2, nullptr) == 2 && slot);
            auto* rows = reinterpret_cast<Word*>(slot);
            check(rows[-1] == 2);
            for (Word i = 0; i < 2; ++i) check(grow(rows + i * 5, 2) != 0);
            group[1] = group[2] = 2;
            group[3] = slot;
        }
        trace_count = 0;
        const Word seh = __readfsdword(0);
        const Word eax = op ? replace(group.data(), count)
                             : build(&slot, count, source_present ? source.data() : nullptr);
        if (op) slot = group[3];
        const Word expected_eax = static_cast<std::int32_t>(capacity) <= 0 ? seh :
                                  source_present ? 0 : capacity;
        if (eax != expected_eax) {
            std::fprintf(stderr, "op=%u count=%08x step=%08x source=%u EAX=%08x expected=%08x\n",
                         op, count, step, source_present, eax, expected_eax);
            std::abort();
        }
        check(source == source_before && data == data_before);
        const bool live = static_cast<std::int32_t>(capacity) > 0;
        check((slot != 0) == live);
        std::array<Word, 3 + 5 + 5 + 32 + 8 * 69 + 1 + 16 * 3> result{};
        result[0] = static_cast<std::int32_t>(capacity) <= 0 ? 0xf5f5f5f5 : eax;
        result[1] = live;
        result[2] = live ? reinterpret_cast<Word*>(slot)[-1] : 0;
        if (op) {
            check(group[0] == ptr(image + 0x39ba8));
            std::copy(group.begin(), group.end(), result.begin() + 3);
            result[3] = ImageBase + 0x39ba8;
            result[6] = group[3] != 0;
        }
        std::copy(source.begin(), source.end(), result.begin() + 8);
        result[8] = ImageBase + 0x392dc;
        result[11] = 1;
        std::copy(data.begin(), data.end(), result.begin() + 13);
        if (live) {
            const auto* rows = reinterpret_cast<const Word*>(slot);
            check(rows[-1] == capacity);
            for (Word i = 0; i < capacity; ++i) {
                const Word* row = rows + i * 5;
                check(row[0] == ptr(image + 0x392dc));
                Word* out = result.data() + 45 + i * 69;
                out[0] = ImageBase + 0x392dc;
                out[1] = row[1]; out[2] = row[2]; out[3] = row[3] != 0; out[4] = row[4];
                if (source_present && static_cast<std::int32_t>(size) > 0) {
                    check(row[3] && row[1] == size);
                    check(row[2] <= 16);
                    std::copy_n(reinterpret_cast<const Word*>(row[3]), row[2] * 4, out + 5);
                }
            }
        }
        Word* events = result.data() + 45 + 8 * 69;
        check(trace_count <= 16);
        *events++ = trace_count;
        for (Word i = 0; i < trace_count; ++i) {
            *events++ = trace[i].kind;
            *events++ = trace[i].value;
            *events++ = trace[i].site;
        }
        if (live) {
            const auto* rows = reinterpret_cast<const Word*>(slot);
            check(destroy(const_cast<Word*>(rows), 3) == slot - 4);
        }
        for (Word i = 0; i < address_count; ++i) check(!allocated[i]);
        write_words(result.data(), sizeof(result));
    }
    for (auto i = patches.rbegin(); i != patches.rend(); ++i) restore_call(image, *i);
}

static int capture_exception(EXCEPTION_POINTERS* pointers, const BYTE* image, BYTE* output) {
    const auto* record = pointers->ExceptionRecord;
    check(record->ExceptionCode == 0xe06d7363 && record->ExceptionFlags == 1);
    check(record->NumberParameters == 3 && record->ExceptionInformation[0] == 0x19930520);
    check(record->ExceptionInformation[2] == ptr(image + 0x3a53c));
    const auto* object = reinterpret_cast<const BYTE*>(record->ExceptionInformation[1]);
    check(*reinterpret_cast<const Word*>(object) == ptr(image + 0x39be0));
    const std::array<Word, 6> normalized = {
        record->ExceptionCode, record->ExceptionFlags, 3, 0x19930520, 0x4000, ImageBase + 0x3a53c
    };
    std::memcpy(output, normalized.data(), sizeof(normalized));
    std::memcpy(output + sizeof(normalized), object, 263);
    const Word table = ImageBase + 0x39be0;
    std::memcpy(output + sizeof(normalized), &table, sizeof(table));
    return EXCEPTION_EXECUTE_HANDLER;
}

// Keep SEH in a function without C++ objects requiring unwinding.
static bool occupied_call(const BYTE* image, Word* slot, BYTE* output) {
    using Build = Word (__fastcall*)(Word*, Word, Word*);
    const auto build = reinterpret_cast<Build>(const_cast<BYTE*>(image) + 0x2c0a0);
    __try {
        build(slot, 0, nullptr);
        return false;
    } __except (capture_exception(GetExceptionInformation(), image, output)) {
        return true;
    }
}

static void occupied_cases(const BYTE* image) {
    Word value;
    while (read_words(&value, sizeof(value))) {
        check(value != 0);
        Word slot = value;
        std::array<BYTE, 24 + 263 + 4> result{};
        check(occupied_call(image, &slot, result.data()));
        std::memcpy(result.data() + 24 + 263, &slot, sizeof(slot));
        write_words(result.data(), result.size());
    }
}

static std::array<Word, 20> owner_snapshot(const BYTE* image, const std::array<Word, 20>& storage,
                                            bool live) {
    auto result = storage;
    auto* owner = result.data() + 2;
    check(owner[0] == ptr(image + 0x39ba4));
    check(owner[1] == ptr(image + 0x39ba8) && owner[6] == ptr(image + 0x39ba8));
    owner[0] = ImageBase + 0x39ba4;
    owner[1] = owner[6] = ImageBase + 0x39ba8;
    if (live) {
        check(owner[4] && owner[9] && owner[4] != owner[9]);
        owner[4] = 1;
        owner[9] = 2;
    } else {
        check(owner[4] == 0 && owner[9] == 0);
    }
    return result;
}

static void owner_cases(const BYTE* image) {
    using Construct = Word (__fastcall*)(Word*);
    using Destroy = Word (__fastcall*)(Word*);
    using NetNumber = Word (__cdecl*)();
    const auto construct = reinterpret_cast<Construct>(const_cast<BYTE*>(image) + 0x2b0c0);
    const auto destroy = reinterpret_cast<Destroy>(const_cast<BYTE*>(image) + 0x2b1d0);
    const auto net = reinterpret_cast<NetNumber>(const_cast<BYTE*>(image) + 0x2c8ee);
    Word seed;
    while (read_words(&seed, sizeof(seed))) {
        std::array<Word, 20> storage{};
        for (Word i = 0; i < storage.size(); ++i) storage[i] = seed + i * 0x9e3779b9u;
        Word* const owner = storage.data() + 2;
        check(construct(owner) == ptr(owner));
        const Word player = net();
        check(owner[15] == ((player & 0x7f) << 24));
        const auto before = owner_snapshot(image, storage, true);
        write_words(&player, sizeof(player));
        write_words(before.data(), sizeof(before));
        for (Word group = 0; group < 2; ++group) {
            const Word active = group ? 128 : 32;
            const Word* rows = reinterpret_cast<const Word*>(owner[group ? 9 : 4]);
            check(rows[-1] == active + 1);
            for (Word i = 0; i <= active; ++i) {
                Word* row = const_cast<Word*>(rows + i * 5);
                check(row[0] == ptr(image + 0x392dc));
                check(row[1] == 0 && row[2] == (i < active ? 8u : 0u));
                check((row[3] != 0) == (i < active) && row[4] == (i < active ? 4u : 16u));
                Row output{ImageBase + 0x392dc, row[1], row[2], row[3] != 0, row[4]};
                write_words(output.data(), sizeof(output));
                row[1] = seed ^ i;
                row[2] = seed + i;
                row[4] = seed - i;
            }
        }
        const Word first_base = owner[4] - 4;
        check(destroy(owner) == first_base);
        const auto after = owner_snapshot(image, storage, false);
        write_words(after.data(), sizeof(after));
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool grow = std::wcscmp(argv[2], L"--grow-stdio") == 0;
    const bool owner = std::wcscmp(argv[2], L"--owner-stdio") == 0;
    const bool arrays = std::wcscmp(argv[2], L"--arrays-stdio") == 0;
    const bool occupied = std::wcscmp(argv[2], L"--occupied-stdio") == 0;
    if (!grow && !owner && !arrays && !occupied) return 2;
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
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    if (grow) grow_cases(reinterpret_cast<const BYTE*>(module));
    else if (arrays) array_cases(reinterpret_cast<const BYTE*>(module));
    else if (occupied) occupied_cases(reinterpret_cast<const BYTE*>(module));
    else owner_cases(reinterpret_cast<const BYTE*>(module));
    return FreeLibrary(module) ? 0 : 5;
}
