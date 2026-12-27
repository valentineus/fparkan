// ArealMap.dll 0x1d910. Build with the x86 MSVC tools and /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>
#include <vector>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static constexpr Word base_image = 0x10000000;
static constexpr Word system_id = 0x4000;
static constexpr Word table_id = 0x7000;
static constexpr Word descriptors_id = 0x9000;
static Word image, mode, row_count, count_calls, allocation_serial;
static std::array<Word, 0x2ac / 4> system_words;
static std::array<Word, 9> system_table, typed_table, untyped_table;
struct Row { Word table, value; };
static std::array<Row, 8> rows;
static std::array<Word, 64> descriptors;
static std::array<Word, 64> alternate;
struct Allocation { Word address, size, id; };
static std::vector<Allocation> allocations;
static std::vector<Word> events;
static std::array<Word, 6> exception_record;
static std::array<BYTE, 264> exception_bytes;

static Word ptr(const void* value) { return reinterpret_cast<Word>(value); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalize(Word value) {
    if (value >= ptr(system_words.data()) && value - ptr(system_words.data()) < sizeof(system_words))
        return system_id + value - ptr(system_words.data());
    if (value == ptr(system_table.data())) return table_id;
    if (value == ptr(typed_table.data())) return 0x7100;
    if (value == ptr(untyped_table.data())) return 0x7200;
    if (value >= ptr(rows.data()) && value - ptr(rows.data()) < sizeof(rows))
        return 0x5000 + ((value - ptr(rows.data())) / sizeof(Row)) * 0x20;
    if (value == ptr(descriptors.data())) return descriptors_id;
    if (value == ptr(alternate.data())) return 0xb000;
    for (const auto& allocation : allocations)
        if (value == allocation.address) return allocation.id;
    if (value >= image && value - image < 0x50000) return base_image + value - image;
    return value;
}
static void event(std::initializer_list<Word> values) {
    events.insert(events.end(), values.begin(), values.end());
}

static __declspec(noinline) Word __stdcall count_areas(Word* self) {
    check(self == system_words.data());
    const Word result = mode == 4 && count_calls == 0 ? 2 : row_count;
    ++count_calls;
    event({1, ptr(_ReturnAddress()) - image - 3, result});
    return result;
}
static __declspec(noinline) Word __stdcall get_area(Word* self, Word index) {
    check(self == system_words.data() && index < row_count);
    event({2, ptr(_ReturnAddress()) - image - 3, index, 0x5000 + index * 0x20});
    return ptr(&rows[index]);
}
static __declspec(noinline) Word __fastcall log_open(Word self, Word, Word arg) {
    // Capture the caller before entering the shared recorder.
    const Word site = ptr(_ReturnAddress()) - image - 5;
    event({4, site, 0x2d360, normalize(self), arg});
    if (mode == 36 && site == 0x1def6) {
        system_words[0x1c0 / 4] = 7;
        system_words[0x1bc / 4] = 9;
    }
    if (mode == 39 && site == 0x1def6) {
        const Word signaling = 0x7f800001;
        __asm { fld dword ptr [signaling] }
        __asm { fstp st(0) }
    }
    return image + 0x43420;
}
static __declspec(noinline) Word __fastcall log_string(Word self, Word, Word arg) {
    const Word site = ptr(_ReturnAddress()) - image - 5;
    event({4, site, 0x2ced0, normalize(self), normalize(arg)});
    if (mode == 37 && site == 0x1defd) {
        system_words[0x1c0 / 4] = 5;
        system_words[0x1bc / 4] = 9;
    }
    return image + 0x43420;
}
static __declspec(noinline) Word __fastcall log_integer(Word self, Word, Word arg) {
    event({4, ptr(_ReturnAddress()) - image - 5, 0x2cfe0, normalize(self), arg});
    return image + 0x43420;
}
static __declspec(noinline) Word __fastcall log_float(Word self, Word, Word arg) {
    event({4, ptr(_ReturnAddress()) - image - 5, 0x2d250, normalize(self), arg});
    return image + 0x43420;
}
static __declspec(noinline) Word __cdecl allocate_words(Word size) {
    const Word serial = allocation_serial++;
    if (serial == 0 && (mode == 34 || mode == 35)) {
        system_words[0x1bc / 4] = mode == 34 ? 2 : 1;
        system_words[0x1c0 / 4] = mode == 34 ? 3 : 1;
        system_words[0x1c4 / 4] = ptr(alternate.data());
    }
    if ((mode == 32 && serial == 0) || (mode == 33 && serial == 1)) {
        event({3, ptr(_ReturnAddress()) - image - 5, size, 0});
        return 0;
    }
    void* memory = std::malloc(size);
    check(memory != nullptr);
    std::memset(memory, 0xcc, size);
    const Word id = 0x10000 + serial * 0x10000;
    allocations.push_back({ptr(memory), size, id});
    event({3, ptr(_ReturnAddress()) - image - 5, size, id});
    return ptr(memory);
}
static __declspec(noinline) Word __cdecl delete_words(Word address) {
    for (auto it = allocations.begin(); it != allocations.end(); ++it) {
        if (it->address != address) continue;
        const Word site = ptr(_ReturnAddress()) - image - 5;
        event({5, site, it->id, it->size / 4});
        for (Word i = 0; i < it->size / 4; ++i) {
            Word value;
            std::memcpy(&value, reinterpret_cast<const void*>(address + i * 4), 4);
            events.push_back(value);
        }
        std::free(reinterpret_cast<void*>(address));
        allocations.erase(it);
        if (mode == 38 && site == 0x2838c) {
            system_words[0x1bc / 4] = 1;
            system_words[0x1c0 / 4] = 1;
            system_words[0x1c4 / 4] = ptr(alternate.data());
        }
        return 0x12345678;
    }
    std::abort();
}

struct Patch {
    Word address;
    std::array<unsigned char, 5> saved;
    void install(Word target, const void* hook) {
        address = image + target;
        auto* code = reinterpret_cast<unsigned char*>(address);
        std::memcpy(saved.data(), code, 5);
        DWORD old, ignored;
        check(VirtualProtect(code, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
        code[0] = 0xe9;
        const Word relative = ptr(hook) - (address + 5);
        std::memcpy(code + 1, &relative, 4);
        check(FlushInstructionCache(GetCurrentProcess(), code, 5) != 0);
        check(VirtualProtect(code, 5, old, &ignored) != 0);
    }
    void restore() const {
        auto* code = reinterpret_cast<unsigned char*>(address);
        DWORD old, ignored;
        check(VirtualProtect(code, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
        std::memcpy(code, saved.data(), 5);
        check(FlushInstructionCache(GetCurrentProcess(), code, 5) != 0);
        check(VirtualProtect(code, 5, old, &ignored) != 0);
    }
};

static Word random_word(Word& seed) { return seed = seed * 1664525u + 1013904223u; }
static void fixture() {
    system_words.fill(0);
    descriptors.fill(0);
    alternate.fill(0);
    const std::array<Word, 6> alternate_hits = {2, 4, 1, 3, 4, 5};
    for (Word i = 0; i < alternate_hits.size(); ++i) alternate[i] = alternate_hits[i] << 22;
    system_table.fill(0);
    typed_table.fill(0);
    untyped_table.fill(0);
    system_table[5] = ptr(reinterpret_cast<const void*>(count_areas));
    system_table[6] = ptr(reinterpret_cast<const void*>(get_area));
    typed_table[8] = 1;
    system_words[0] = ptr(system_table.data());
    system_words[0x1c4 / 4] = ptr(descriptors.data());
    for (auto& row : rows) row = {ptr(untyped_table.data()), 0};
    if (mode == 0) {
        row_count = 0;
    } else if (mode == 1) {
        row_count = 3;
        system_words[0x198 / 4] = 0xc1200000;
        system_words[0x19c / 4] = 0xc1a00000;
        system_words[0x1a4 / 4] = 0x41200000;
        system_words[0x1a8 / 4] = 0x41a00000;
        system_words[0x1bc / 4] = 2;
        system_words[0x1c0 / 4] = 2;
        rows[0] = {ptr(typed_table.data()), 3};
        rows[1] = {ptr(untyped_table.data()), 5};
        rows[2] = {ptr(typed_table.data()), 9};
        const std::array<Word, 4> hits = {0, 2, 2, 5};
        for (Word i = 0; i < hits.size(); ++i) descriptors[i] = hits[i] << 22;
    } else if (mode == 2 || mode == 32 || mode == 33) {
        row_count = 5;
        system_words[0x198 / 4] = 0xc3800000;
        system_words[0x19c / 4] = 0xc3000000;
        system_words[0x1a4 / 4] = 0x43800000;
        system_words[0x1a8 / 4] = 0x43c00000;
        system_words[0x1bc / 4] = 3;
        system_words[0x1c0 / 4] = 2;
        const std::array<Word, 5> values = {0, 1, 0x01000001, 0xffffffff, 0x7fffffff};
        const std::array<Word, 6> hits = {0, 1, 15, 17, 17, 4};
        for (Word i = 0; i < row_count; ++i)
            rows[i] = {ptr(typed_table.data()), values[i]};
        for (Word i = 0; i < hits.size(); ++i) descriptors[i] = hits[i] << 22;
    } else if (mode >= 34 && mode <= 39) {
        row_count = 1;
        system_words[0x198 / 4] = 0xc3800000;
        system_words[0x19c / 4] = 0xc3000000;
        system_words[0x1a4 / 4] = 0x43800000;
        system_words[0x1a8 / 4] = 0x43c00000;
        system_words[0x1bc / 4] = 3;
        system_words[0x1c0 / 4] = 2;
        rows[0] = {ptr(typed_table.data()), 3};
        const std::array<Word, 6> hits = {1, mode == 38 ? 20u : 2u, 3, 4, 5, 6};
        for (Word i = 0; i < hits.size(); ++i) descriptors[i] = hits[i] << 22;
    } else {
        Word seed = 0x341235u ^ mode;
        const std::array<Word, 8> values = {
            0, 1, 0xffffffff, 0x01000001, 0x7fffffff, 0x80000000, 13, 37};
        const std::array<Word, 6> bounds = {
            0, 0x80000000, 0x42c80000, 0x43800000, 0x7fc01234, 0x7f800000};
        row_count = mode == 4 ? 4 : random_word(seed) % 9;
        for (Word i = 0; i < row_count; ++i) {
            const Word value = values[random_word(seed) % values.size()];
            const Word typed = random_word(seed) & 1;
            rows[i] = {ptr(typed ? typed_table.data() : untyped_table.data()), value};
        }
        system_words[0x198 / 4] = bounds[random_word(seed) % bounds.size()];
        system_words[0x19c / 4] = bounds[random_word(seed) % bounds.size()];
        system_words[0x1a4 / 4] = bounds[random_word(seed) % bounds.size()];
        system_words[0x1a8 / 4] = bounds[random_word(seed) % bounds.size()];
        const Word width = random_word(seed) % 5;
        const Word height = random_word(seed) % 4;
        system_words[0x1bc / 4] = width;
        system_words[0x1c0 / 4] = height;
        for (Word i = 0; i < width * height; ++i)
            descriptors[i] = (random_word(seed) % 32) << 22 | i;
    }
}
static void word(Word value) { check(std::fwrite(&value, sizeof(value), 1, stdout) == 1); }
static int capture_exception(EXCEPTION_POINTERS* pointers) {
    const auto* record = pointers->ExceptionRecord;
    if (record->ExceptionCode != 0xe06d7363 || record->NumberParameters != 3)
        return EXCEPTION_CONTINUE_SEARCH;
    check(record->ExceptionFlags == 1 && record->ExceptionInformation[0] == 0x19930520);
    check(record->ExceptionInformation[2] == image + 0x3a53c);
    const auto* object = reinterpret_cast<const BYTE*>(record->ExceptionInformation[1]);
    check(*reinterpret_cast<const Word*>(object) == image + 0x39be0);
    exception_record = {record->ExceptionCode, record->ExceptionFlags, 3, 0x19930520,
        0xa000, base_image + 0x3a53c};
    std::memcpy(exception_bytes.data(), object, 263);
    const Word table = base_image + 0x39be0;
    std::memcpy(exception_bytes.data(), &table, 4);
    return EXCEPTION_EXECUTE_HANDLER;
}
using Rebuild = Word (__fastcall*)(Word*, Word, Word, Word);
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);
// SEH cannot be used in a function with C++ objects requiring unwinding.
static __declspec(noinline) bool rebuild_failed(Rebuild rebuild, Word* system, Word* result, FpuImage* after) {
    __try {
        *result = rebuild(system, 0, 128, 128);
        __asm { mov eax, after }
        __asm { fnsave [eax] }
        return false;
    } __except (capture_exception(GetExceptionInformation())) {
        return true;
    }
}
static void run() {
    std::array<Patch, 6> patches;
    const std::array<Word, 6> targets = {0x2d360, 0x2ced0, 0x2cfe0, 0x2d250, 0x2e244, 0x2e1ce};
    const std::array<const void*, 6> hooks = {
        reinterpret_cast<const void*>(log_open), reinterpret_cast<const void*>(log_string),
        reinterpret_cast<const void*>(log_integer), reinterpret_cast<const void*>(log_float),
        reinterpret_cast<const void*>(allocate_words), reinterpret_cast<const void*>(delete_words)};
    for (Word i = 0; i < patches.size(); ++i) patches[i].install(targets[i], hooks[i]);
    const auto rebuild = reinterpret_cast<Rebuild>(image + 0x1d910);
    constexpr char marker[] = "oracle allocation";
    std::array<BYTE, sizeof(marker)> original_message{};
    auto* message = reinterpret_cast<void*>(image + 0x3d2a8);
    std::memcpy(original_message.data(), message, original_message.size());
    DWORD old_protection, ignored;
    check(VirtualProtect(message, sizeof(marker), PAGE_READWRITE, &old_protection) != 0);
    std::memcpy(message, marker, sizeof(marker));
    for (mode = 0; mode < 40; ++mode) {
        fixture();
        events.clear();
        allocations.clear();
        exception_record.fill(0);
        exception_bytes.fill(0);
        allocation_serial = count_calls = 0;
        const unsigned short control = 0x007f;
        const Word seed1 = 0x3fc00000, seed2 = 0xc0100000;
        const bool seeded = mode == 1 || mode >= 34;
        FpuImage before{}, after{};
        __asm { fninit }
        __asm { fldcw control }
        if (seeded) {
            __asm { fld dword ptr [seed1] }
            __asm { fld dword ptr [seed2] }
        }
        __asm { fnsave before }
        const Word live = seeded ? 2 : 0;
        std::memset(before.st + live, 0, (8 - live) * 10);
        __asm { frstor before }
        Word result = 0;
        const bool failed = rebuild_failed(rebuild, system_words.data(), &result, &after);
        check(failed == (mode == 32 || mode == 33));
        check(allocations.empty());
        word(mode);
        word(result);
        word(failed ? 0 : after.control & 0xffff);
        word(failed ? 0 : after.status & 0xffff);
        word(failed ? 0 : after.tags & 0xffff);
        for (Word i = 0; i < sizeof(after.st); i += 4) {
            Word value = 0;
            if (!failed) std::memcpy(&value, reinterpret_cast<const BYTE*>(after.st) + i, 4);
            word(value);
        }
        for (Word value : system_words) word(normalize(value));
        for (Word value : descriptors) word(value);
        for (Word value : alternate) word(value);
        for (Word value : exception_record) word(value);
        for (Word i = 0; i < exception_bytes.size(); i += 4) {
            Word value;
            std::memcpy(&value, exception_bytes.data() + i, 4);
            word(value);
        }
        word(static_cast<Word>(events.size()));
        for (Word value : events) word(value);
    }
    std::memcpy(message, original_message.data(), original_message.size());
    check(VirtualProtect(message, sizeof(marker), old_protection, &ignored) != 0);
    for (Word i = static_cast<Word>(patches.size()); i > 0; --i) patches[i - 1].restore();
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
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
