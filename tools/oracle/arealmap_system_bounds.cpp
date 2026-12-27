// ArealMap.dll 0x1fe00, message 4 with a nonzero argument.
// Build with x86 MSVC /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32.
#include "gog_image.h"
#include <array>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>
#include <vector>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static constexpr Word base_image = 0x10000000, system_id = 0x4000, scene_id = 0x5000;
static constexpr Word terrain_id = 0x6000, rows_id = 0x7000, descriptors_id = 0x9000;
static constexpr Word catch_id = 0xb000, summary_id = 0xc000, detail_id = 0xd000;
static BYTE* image;
static Word mode, serial, height_calls, caught;
static std::array<Word, 0x2ac / 4> system_words;
static std::array<Word, 11> scene_table;
static std::array<Word, 9> terrain_table;
static Word scene, terrain;
static std::array<std::array<Word, 0x78 / 4>, 4> rows;
static std::array<std::array<Word, 9>, 4> records;
static std::array<std::array<Word, 12>, 4> points;
static std::array<Word, 64> descriptors;
static std::array<Word, 24> corners;
static std::array<BYTE, 263> caught_bytes;
static Word summary_address, detail_address;
static std::vector<Word> events;
static std::vector<Word>* capture;
struct Allocation { Word address, size, id; };
static std::vector<Allocation> allocations;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalize(Word value) {
    if (value >= ptr(system_words.data()) && value - ptr(system_words.data()) < sizeof(system_words))
        return system_id + value - ptr(system_words.data());
    if (value >= ptr(rows.data()) && value - ptr(rows.data()) < sizeof(rows))
        return rows_id + value - ptr(rows.data());
    if (value == ptr(&scene)) return scene_id;
    if (value == ptr(&terrain)) return terrain_id;
    if (summary_address != 0 && value == summary_address) return summary_id;
    if (detail_address != 0 && value == detail_address) return detail_id;
    if (value == 0) return 0;
    if (value == ptr(descriptors.data())) return descriptors_id;
    if (value == ptr(reinterpret_cast<const void*>(scene_table.data()))) return 0x5100;
    if (value == ptr(reinterpret_cast<const void*>(terrain_table.data()))) return 0x6100;
    if (value == ptr(reinterpret_cast<const void*>(image + 0x39810))) return base_image + 0x39810;
    if (value == ptr(reinterpret_cast<const void*>(image + 0x39340))) return base_image + 0x39340;
    if (value == ptr(reinterpret_cast<const void*>(image + 0x20300))) return base_image + 0x20300;
    if (value == ptr(reinterpret_cast<const void*>(image + 0x20310))) return base_image + 0x20310;
    if (value == ptr(reinterpret_cast<const void*>(image + 0x43420))) return base_image + 0x43420;
    for (Word i = 0; i < rows.size(); ++i) {
        if (value == ptr(records[i].data())) return 0xe000 + i * 0x100;
        if (value == ptr(points[i].data())) return 0xf000 + i * 0x100;
    }
    for (const auto& allocation : allocations)
        if (value == allocation.address) return allocation.id;
    if (value >= ptr(image) && value - ptr(image) < 0x50000) return base_image + value - ptr(image);
    return value;
}
static void event(std::initializer_list<Word> values) {
    events.insert(events.end(), values.begin(), values.end());
}
static Word site(const void* address, Word instruction_bytes) { return ptr(address) - ptr(image) - instruction_bytes; }
static __declspec(noinline) Word __stdcall query_bounds(Word scene_arg, Word kind, Word* out) {
    check(scene_arg == ptr(&scene) && kind == 2);
    event({1, site(_ReturnAddress(), 3), scene_id, 0x5200, kind});
    std::memcpy(out, corners.data(), sizeof(corners));
    return mode == 11 ? 0 : 0xdeadbeef;
}
static __declspec(noinline) Word __fastcall query_height(Word* self, Word kind, Word* point,
    Word* options, Word* out) {
    check(self == &terrain && kind == 2 && options == point + 3 && out == point + 11);
    event({2, site(_ReturnAddress(), 3), terrain_id, 0x6200, kind});
    events.insert(events.end(), point, point + 16);
    const Word n = height_calls++;
    out[7] = 0x3f000000 + n * 0x10000;
    return mode == 8 ? 0 : 1;
}
template<Word Rva> __declspec(noinline) static Word __fastcall log_call(Word receiver, Word, Word arg) {
    const Word at = site(_ReturnAddress(), 5);
    if (at == 0x202cb) check(arg == summary_address && summary_address != 0);
    if (at == 0x202d9) check(arg == detail_address && detail_address != 0);
    event({3, at, Rva, normalize(receiver),
        Rva == 0x2ced0 ? normalize(arg) : arg});
    return ptr(image + 0x43420);
}
static __declspec(noinline) Word __fastcall reset_format(Word receiver, Word) {
    event({6, site(_ReturnAddress(), 5), normalize(receiver)});
    return receiver;
}
static __declspec(noinline) int __cdecl format_call(char* destination, const char* format, ...) {
    const Word at = site(_ReturnAddress(), 5);
    va_list args;
    va_start(args, format);
    if (at == 0x2ca21) {
        const Word code = va_arg(args, Word);
        summary_address = ptr(destination);
        event({7, at, summary_id, normalize(ptr(format)), 1, code});
        std::memset(destination, 0, 0x100);
        std::memcpy(destination, "summary", 8);
    } else if (at == 0x2ca4c) {
        const Word table = va_arg(args, Word), text = va_arg(args, Word);
        detail_address = ptr(destination);
        event({7, at, detail_id, normalize(ptr(format)), 2, normalize(table), catch_id + 8});
        std::memcpy(caught_bytes.data(), reinterpret_cast<const void*>(text - 8), caught_bytes.size());
        Word original_vtable;
        std::memcpy(&original_vtable, caught_bytes.data(), 4);
        check(original_vtable == ptr(image + 0x39be0));
        const Word vtable = base_image + 0x39be0;
        std::memcpy(caught_bytes.data(), &vtable, 4);
        std::memset(destination, 0, 0x100);
        std::memcpy(destination, "detail", 7);
        caught = 1;
    } else {
        std::abort();
    }
    va_end(args);
    return 0;
}
static __declspec(noinline) Word __cdecl allocate_words(Word size) {
    const Word n = serial++;
    const bool fail = (mode == 4 && n == 0) || (mode == 5 && n == 1)
        || (mode == 6 && n == 1) || (mode == 7 && n == 2);
    if (fail) {
        event({4, site(_ReturnAddress(), 5), size, 0});
        return 0;
    }
    void* data = std::malloc(size);
    check(data != nullptr);
    std::memset(data, 0xcc, size);
    const Word id = 0x10000 + n * 0x10000;
    allocations.push_back({ptr(data), size, id});
    event({4, site(_ReturnAddress(), 5), size, id});
    return ptr(data);
}
static __declspec(noinline) Word __cdecl delete_words(Word address) {
    for (auto it = allocations.begin(); it != allocations.end(); ++it) {
        if (it->address != address) continue;
        event({5, site(_ReturnAddress(), 5), it->id, it->size / 4});
        const auto* words = reinterpret_cast<const Word*>(address);
        events.insert(events.end(), words, words + it->size / 4);
        std::free(reinterpret_cast<void*>(address));
        allocations.erase(it);
        return 0x12345678;
    }
    std::abort();
}
struct Patch {
    BYTE* address;
    std::array<BYTE, 5> bytes;
    void install(Word rva, const void* hook) {
        address = image + rva;
        std::memcpy(bytes.data(), address, 5);
        DWORD old, ignored;
        check(VirtualProtect(address, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
        address[0] = 0xe9;
        const Word relative = ptr(hook) - ptr(address + 5);
        std::memcpy(address + 1, &relative, 4);
        check(VirtualProtect(address, 5, old, &ignored) != 0);
        check(FlushInstructionCache(GetCurrentProcess(), address, 5) != 0);
    }
    void restore() const {
        DWORD old, ignored;
        check(VirtualProtect(address, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
        std::memcpy(address, bytes.data(), 5);
        check(VirtualProtect(address, 5, old, &ignored) != 0);
        check(FlushInstructionCache(GetCurrentProcess(), address, 5) != 0);
    }
};
struct DataPatch {
    BYTE* address;
    std::vector<BYTE> bytes;
    void install(Word rva, const void* replacement, Word size) {
        address = image + rva;
        bytes.assign(address, address + size);
        DWORD old, ignored;
        check(VirtualProtect(address, size, PAGE_READWRITE, &old) != 0);
        std::memcpy(address, replacement, size);
        check(VirtualProtect(address, size, old, &ignored) != 0);
    }
    void restore() const {
        DWORD old, ignored;
        check(VirtualProtect(address, bytes.size(), PAGE_READWRITE, &old) != 0);
        std::memcpy(address, bytes.data(), bytes.size());
        check(VirtualProtect(address, bytes.size(), old, &ignored) != 0);
    }
};
static void fixture() {
    system_words.fill(0); scene_table.fill(0); terrain_table.fill(0); descriptors.fill(0);
    for (auto& row : rows) row.fill(0);
    for (auto& record : records) record.fill(0);
    for (auto& point : points) point.fill(0);
    scene_table[10] = ptr(reinterpret_cast<const void*>(query_bounds));
    terrain_table[8] = ptr(reinterpret_cast<const void*>(query_height));
    scene = ptr(scene_table.data()); terrain = ptr(terrain_table.data());
    system_words[0] = ptr(image + 0x39810);
    system_words[0x10 / 4] = ptr(&scene);
    system_words[0x18 / 4] = ptr(&terrain);
    system_words[0x30 / 4] = ptr(rows[0].data());
    system_words[0x1c4 / 4] = ptr(descriptors.data());
    const std::array<Word, 12> counts = {0, 1, 3, 2, 1, 2, 1, 1, 2, 1, 2, 1};
    const std::array<std::array<Word, 3>, 12> vertices = {{
        {0, 0, 0}, {2, 0, 0}, {3, 0, 2}, {1, 2, 0}, {2, 0, 0}, {2, 2, 0},
        {0, 0, 0}, {1, 0, 0}, {3, 1, 0}, {2, 0, 0}, {1, 2, 0}, {2, 0, 0}}};
    const Word count = counts[mode];
    system_words[0x28 / 4] = system_words[0x3c / 4] = count;
    for (Word i = 0; i < 4; ++i) {
        rows[i][1] = ptr(records[i].data());
        rows[i][2] = vertices[mode][i < 3 ? i : 0];
        rows[i][3] = ptr(points[i].data());
        rows[i][0x64 / 4] = ptr(image + 0x39340);
        rows[i][0x74 / 4] = 16;
        records[i][8] = (i & 1) == 0 ? 1 : 0;
        for (Word j = 0; j < 4; ++j) {
            points[i][j * 3] = 0x3f800000 + i * 0x100000 + j * 0x10000;
            points[i][j * 3 + 1] = 0xbf800000 + i * 0x100000 + j * 0x10000;
            points[i][j * 3 + 2] = 0;
        }
    }
    system_words[0x1bc / 4] = mode == 0 ? 0 : 3;
    system_words[0x1c0 / 4] = mode == 0 ? 0 : 2;
    const std::array<Word, 6> hits = {1, mode == 7 ? 20u : 2u, 3, 4, 5, 6};
    if (mode != 0 && mode != 6)
        for (Word i = 0; i < hits.size(); ++i) descriptors[i] = hits[i] << 22;
    if (mode == 6) descriptors[0] = 1u << 22;
    const std::array<Word, 24> ordinary = {
        0xc3160000, 0xc2c80000, 0xc1200000, 0x43160000, 0xc2c80000, 0xc1200000,
        0xc3160000, 0x42c80000, 0xc1200000, 0x43160000, 0x42c80000, 0xc1200000,
        0xc3160000, 0xc2c80000, 0x41200000, 0x43160000, 0xc2c80000, 0x41200000,
        0xc3160000, 0x42c80000, 0x41200000, 0x43160000, 0x42c80000, 0x41200000};
    corners = ordinary;
    if (mode == 3) { corners[0] = 0x7fc01234; corners[4] = 0x7f800001; corners[8] = 0x80000000; }
    if (mode == 9) { corners[0] = 0x80000000; corners[3] = 0; corners[6] = 1; corners[11] = 0x7f800000; }
    if (mode == 10) {
        system_words[0x1bc / 4] = 0xffffffff; system_words[0x1c0 / 4] = 0xffffffff;
    }
    if (mode == 11) {
        system_words[0x1bc / 4] = 1; system_words[0x1c0 / 4] = 1;
        corners.fill(0x3f800000);
    }
}
static void word(Word value) {
    if (capture) capture->push_back(value);
    else check(std::fwrite(&value, 4, 1, stdout) == 1);
}
struct FpuImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpuImage) == 108);
using Message = Word (__fastcall*)(Word*, Word, Word);
static __declspec(noinline) Word call_message(Word test, FpuImage* output) {
    const auto message = reinterpret_cast<Message>(image + 0x1fe00);
    const auto secondary = reinterpret_cast<Message>(image + 0x2b0b0);
    const unsigned short control = 0x007f;
    const Word seed1 = 0x3fc00000, seed2 = 0xc0100000;
    FpuImage before{}, after{};
    __asm { fninit }
    __asm { fldcw control }
    __asm { fld dword ptr [seed1] }
    __asm { fld dword ptr [seed2] }
    __asm { fnsave before }
    std::memset(before.st + 2, 0, 60);
    __asm { frstor before }
    const Word result = test < 12 ? message(system_words.data(), 4, 0x12340000 + mode)
        : secondary(system_words.data() + 1, 4, 0x12340000 + mode);
    __asm { fnsave after }
    *output = after;
    return result;
}
static void run(bool property) {
    std::array<Patch, 9> patches;
    const std::array<Word, 9> targets = {0x2d360, 0x2ced0, 0x2cfe0, 0x2d250, 0x2d0f0,
        0x2e244, 0x2e1ce, 0x2e460, 0x2ce40};
    const std::array<const void*, 9> hooks = {
        reinterpret_cast<const void*>(log_call<0x2d360>), reinterpret_cast<const void*>(log_call<0x2ced0>),
        reinterpret_cast<const void*>(log_call<0x2cfe0>), reinterpret_cast<const void*>(log_call<0x2d250>),
        reinterpret_cast<const void*>(log_call<0x2d0f0>),
        reinterpret_cast<const void*>(allocate_words), reinterpret_cast<const void*>(delete_words),
        reinterpret_cast<const void*>(format_call), reinterpret_cast<const void*>(reset_format)};
    for (Word i = 0; i < patches.size(); ++i) patches[i].install(targets[i], hooks[i]);
    constexpr char marker[] = "oracle allocation";
    const Word fallback = 0x3f400000;
    std::array<DataPatch, 3> data;
    data[0].install(0x3d264, marker, sizeof(marker));
    data[1].install(0x3d2a8, marker, sizeof(marker));
    data[2].install(0x394fc, &fallback, sizeof(fallback));
    const auto execute = [&](Word test, const std::array<Word, 74>* request) {
        mode = test % 12;
        fixture();
        if (request) {
            std::memcpy(corners.data(), request->data() + 2, sizeof(corners));
            for (Word i = 0; i < points.size(); ++i)
                std::memcpy(points[i].data(), request->data() + 26 + i * 12, sizeof(points[i]));
        }
        events.clear(); allocations.clear(); caught_bytes.fill(0);
        serial = height_calls = caught = summary_address = detail_address = 0;
        FpuImage after{};
        const Word result = call_message(test, &after);
        word(test); word(normalize(result)); word(caught);
        word(caught ? 0 : after.control & 0xffff);
        word(caught ? 0 : after.status & 0xffff);
        word(caught ? 0 : after.tags & 0xffff);
        for (Word i = 0; i < sizeof(after.st); i += 4) {
            Word value = 0;
            if (!caught) std::memcpy(&value, reinterpret_cast<const BYTE*>(after.st) + i, 4);
            word(value);
        }
        for (Word value : system_words) word(normalize(value));
        for (const auto& row : rows) for (Word value : row) word(normalize(value));
        for (Word value : descriptors) word(value);
        for (const auto& record : records) for (Word value : record) word(value);
        for (const auto& point : points) for (Word value : point) word(value);
        for (Word value : corners) word(value);
        if (caught) for (BYTE value : caught_bytes) word(value);
        word(static_cast<Word>(allocations.size()));
        for (const auto& allocation : allocations) {
            word(allocation.id); word(allocation.size / 4);
            const auto* values = reinterpret_cast<const Word*>(allocation.address);
            for (Word i = 0; i < allocation.size / 4; ++i) word(values[i]);
            std::free(reinterpret_cast<void*>(allocation.address));
        }
        word(static_cast<Word>(events.size()));
        for (Word value : events) word(value);
    };
    if (property) {
        std::array<Word, 74> request;
        while (std::fread(request.data(), 4, request.size(), stdin) == request.size()) {
            check(request[0] < 12 && request[1] < 2);
            std::vector<Word> result;
            capture = &result;
            execute(request[0] + 12 * request[1], &request);
            capture = nullptr;
            std::array<Word, 4096> reply{};
            check(result.size() <= reply.size());
            std::memcpy(reply.data(), result.data(), result.size() * sizeof(Word));
            check(std::fwrite(reply.data(), 4, reply.size(), stdout) == reply.size());
        }
        check(std::feof(stdin) && !std::ferror(stdin));
    } else {
        for (Word test = 0; test < 24; ++test) execute(test, nullptr);
    }
    for (Word i = 3; i > 0; --i) data[i - 1].restore();
    for (Word i = static_cast<Word>(patches.size()); i > 0; --i) patches[i - 1].restore();
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--property") != 0)) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<BYTE*>(module);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    if (argc == 3) check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    run(argc == 3);
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
