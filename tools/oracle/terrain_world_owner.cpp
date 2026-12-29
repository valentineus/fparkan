// GOG Terrain bounds and GetWorld lifetime through the normal x86 loader.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static constexpr Word Owner = 0x05100000;
static constexpr Word Buffer = 0x05110000;
static constexpr Word Interface = Owner + 0x138;
static constexpr Word ImageBase = 0x10000000;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

static void check(bool condition) { if (!condition) std::abort(); }

struct Bounds {
    std::array<Word, 2> before;
    std::array<Word, 24> data;
    std::array<Word, 2> after;
};
struct BoundsRequest { Word selector; Bounds source, output; };
struct BoundsReply { Word eax; Bounds source, output; };

static_assert(sizeof(void*) == 4 && sizeof(BoundsRequest) == 228 && sizeof(BoundsReply) == 228);

static bool bounds(const BYTE* image, const BoundsRequest& input, BoundsReply& output) {
    std::array<Word, 0x7bf0 / 4> scene{};
    Word* const native_interface = &scene[0x138 / 4];
    Word* const source = &scene[0x7b78 / 4];
    std::memcpy(source, &input.source, sizeof(Bounds));
    *native_interface = ptr(image + 0x64404);
    const Word slot = *reinterpret_cast<const Word*>(image + 0x64404 + 0x28);
    check(slot == ptr(image + 0x11240));
    using Copy = Word(__stdcall*)(Word*, Word, Word*);
    output.output = input.output;
    const auto copy = reinterpret_cast<Copy>(slot);
    check(copy(native_interface, input.selector, output.output.data.data()) == ptr(native_interface));
    output.eax = Interface;
    std::memcpy(&output.source, source, sizeof(Bounds));
    return true;
}

struct WorldCycle {
    Word created, cached, published, flag, queue;
    std::array<Word, 22> words;
    Word released, retained_address, flag_after_release;
};
struct WorldReply { std::array<WorldCycle, 2> cycles; };
static_assert(sizeof(WorldCycle) == 120 && sizeof(WorldReply) == 240);

// Enumerate this fixture's heaps without changing allocator behavior. A CRT
// suballocation may be invisible here; report that case explicitly.
static Word heap_membership(Word address) {
    HANDLE heaps[64]{};
    const DWORD count = GetProcessHeaps(64, heaps);
    check(count != 0 && count <= 64);
    for (DWORD i = 0; i < count; ++i) {
        if (!HeapLock(heaps[i])) continue;
        PROCESS_HEAP_ENTRY entry{};
        Word found = 0;
        while (HeapWalk(heaps[i], &entry)) {
            if ((entry.wFlags & PROCESS_HEAP_ENTRY_BUSY) && ptr(entry.lpData) == address) {
                found = 1;
                break;
            }
        }
        check(HeapUnlock(heaps[i]) != 0);
        if (found) return found;
    }
    return 0;
}

struct LifetimeReply {
    Word initial_flag, initial_slot_empty, cached_same, storage_nonnull;
    Word owner_before, storage_before, owner_after, storage_after;
    Word null_release_eax, null_release_flag, slot_retained, live_release_eax;
    Word final_flag, empty_destroy_table, empty_destroy_storage;
    Word destroy_storage_before, destroy_storage_after, destroy_owner_after;
    Word destroy_table, destroy_field_retained, second_owner_after;
};
static_assert(sizeof(LifetimeReply) == 84);

static bool lifetime_detail(const BYTE* image, const Word& request, LifetimeReply& output) {
    if (request != 1) return false;
    using GetWorld = Word*(__cdecl*)();
    using Release = Word(__fastcall*)(Word*);
    const auto get = reinterpret_cast<GetWorld>(image + 0x166a0);
    const auto release = reinterpret_cast<Release>(image + 0x167d0);
    const auto destroy = reinterpret_cast<Release>(image + 0x16760);
    const auto* slot = reinterpret_cast<const Word*>(image + 0x71a80);
    const auto* flag = reinterpret_cast<const Word*>(image + 0x71a84);
    // Each packet ends with the singleton released. The slot can retain a
    // previous address, so only the first packet has an initially empty slot.
    output.initial_flag = *flag;
    output.initial_slot_empty = *slot == 0;
    check(*flag == 0);
    Word* const owner = get();
    check(owner && *slot == ptr(owner));
    const Word storage = owner[0x88 / 4];
    output.cached_same = get() == owner;
    output.storage_nonnull = storage != 0;
    check(storage && storage != ptr(owner));
    output.owner_before = heap_membership(ptr(owner));
    output.storage_before = heap_membership(storage);
    const Word former = ptr(owner);
    output.live_release_eax = release(owner);
    output.final_flag = *flag;
    check(*slot == former);
    output.owner_after = heap_membership(former);
    output.storage_after = heap_membership(storage);
    output.null_release_eax = release(nullptr);
    output.null_release_flag = *flag;
    output.slot_retained = *slot == former;
    // Observe the destructor separately. Its field retains the freed address;
    // clear that field in this fixture before releasing the owner to avoid a
    // second free. The normal release above is unmodified.
    Word* const second = get();
    check(second && *slot == ptr(second));
    const Word second_storage = second[0x88 / 4];
    check(second_storage && second_storage != ptr(second));
    output.destroy_storage_before = heap_membership(second_storage);
    destroy(second);
    output.destroy_storage_after = heap_membership(second_storage);
    output.destroy_owner_after = heap_membership(ptr(second));
    output.destroy_table = second[0] == ptr(image + 0x64628);
    output.destroy_field_retained = second[0x88 / 4] == second_storage;
    second[0x88 / 4] = 0;
    release(second);
    output.second_owner_after = heap_membership(ptr(second));
    // The destructor's null-storage branch is safe on an isolated local object.
    std::array<Word, 0x94 / 4> empty{};
    destroy(empty.data());
    output.empty_destroy_table = empty[0] == ptr(image + 0x64628);
    output.empty_destroy_storage = empty[0x88 / 4];
    return true;
}

struct ScalarRequest {
    Word operation;
    std::array<Word, 39> owner;
    std::array<Word, 3> io;
};
struct ScalarReply {
    Word eax;
    std::array<Word, 39> owner;
    std::array<Word, 3> io;
};
static_assert(sizeof(ScalarRequest) == 172 && sizeof(ScalarReply) == 172);

static bool scalar(const BYTE* image, const ScalarRequest& input, ScalarReply& output) {
    if (input.operation >= 6) return false;
    constexpr Word owner_id = Owner, io_id = Buffer;
    output.owner = input.owner;
    output.io = input.io;
    Word* const owner = output.owner.data() + 1;
    Word* const target = input.operation % 3 == 0 ? output.io.data() + 1 :
                         input.operation % 3 == 1 ? owner + 4 : owner + 3;
    const Word target_id = input.operation % 3 == 0 ? io_id :
                           input.operation % 3 == 1 ? owner_id + 0x10 : owner_id + 0xc;
    const auto* const slots = reinterpret_cast<const Word*>(image + 0x64628);
    check(slots[4] == ptr(image + 0x17ac0) && slots[5] == ptr(image + 0x17ad0));
    using Access = Word(__stdcall*)(Word*, Word*);
    if (input.operation < 3) {
        const Word result = reinterpret_cast<Access>(slots[4])(owner, target);
        check(result == ptr(owner + 3) && *target == result);
        output.eax = owner_id + 0xc;
        *target = output.eax;
    } else {
        const Word result = reinterpret_cast<Access>(slots[5])(owner, target);
        check(result == ptr(target));
        output.eax = target_id;
    }
    return true;
}

static bool world(const BYTE* image, const Word& cycles, WorldReply& output) {
    if (cycles == 0 || cycles > output.cycles.size()) return false;
    using GetWorld = Word*(__cdecl*)();
    using GetQueue = Word(__cdecl*)();
    using Release = Word(__fastcall*)(Word*);
    const auto get = reinterpret_cast<GetWorld>(image + 0x166a0);
    const auto release = reinterpret_cast<Release>(image + 0x167d0);
    const auto world3d = GetModuleHandleW(L"World3D.dll");
    check(world3d != nullptr);
    const auto get_queue = reinterpret_cast<GetQueue>(GetProcAddress(world3d, "GetQueue"));
    check(get_queue != nullptr);
    const auto* published = reinterpret_cast<const Word*>(image + 0x71a80);
    const auto* initialized = reinterpret_cast<const Word*>(image + 0x71a84);
    constexpr std::array<unsigned, 22> offsets = {{
        0, 4, 8, 0xc, 0x1c, 0x20, 0x24, 0x28, 0x2c, 0x30, 0x34,
        0x38, 0x3c, 0x40, 0x44, 0x48, 0x4c, 0x50, 0x54, 0x88, 0x8c, 0x90,
    }};
    for (Word i = 0; i < cycles; ++i) {
        check(*initialized == 0);
        auto* const owner = get();
        check(owner != nullptr && *published == ptr(owner));
        check(owner[0] == ptr(image + 0x64628));
        check(get() == owner);
        const Word queue = get_queue();
        check(owner[8 / 4] == queue && queue == 0);
        check(owner[0x88 / 4] != 0 && owner[0x88 / 4] != ptr(owner));
        auto& cycle = output.cycles[i];
        cycle.created = cycle.cached = cycle.published = Owner;
        cycle.flag = *initialized;
        cycle.queue = queue;
        for (unsigned field = 0; field < offsets.size(); ++field)
            cycle.words[field] = owner[offsets[field] / 4];
        cycle.words[0] = ImageBase + 0x64628;
        cycle.words[19] = Buffer;
        const Word former_address = ptr(owner);
        cycle.released = release(owner);
        check(*published == former_address);
        cycle.retained_address = Owner;
        cycle.flag_after_release = *initialized;
    }
    return true;
}

template<class Input, class Output>
static int process_packets(const BYTE* image, bool (*step)(const BYTE*, const Input&, Output&)) {
    for (;;) {
        Input input{};
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (count == 0 && std::feof(stdin)) return 0;
        if (count != sizeof(input)) return 5;
        Output output{};
        if (!step(image, input, output)) return 6;
        if (std::fwrite(&output, sizeof(output), 1, stdout) != 1) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const bool lifetime = std::wcscmp(argv[2], L"--world-stdio") == 0;
    const bool detail = std::wcscmp(argv[2], L"--lifetime-detail-stdio") == 0;
    const bool scalar_mode = std::wcscmp(argv[2], L"--scalar-stdio") == 0;
    if (!lifetime && !detail && !scalar_mode && std::wcscmp(argv[2], L"--bounds-stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> expected = {
        0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe,
        0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96,
        0xab, 0x46, 0xda, 0x77, 0x99, 0xf2, 0x5a, 0x15,
        0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad,
    };
    std::vector<wchar_t> path;
    const HANDLE checked = open_gog_image(argv[1], 499712, expected, path);
    if (checked == nullptr) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    const DWORD load_error = GetLastError();
    CloseHandle(checked);
    if (!module) {
        std::fprintf(stderr, "Terrain.dll: loader error %lu\n", load_error);
        return 4;
    }
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    const auto* image = reinterpret_cast<const BYTE*>(module);
    const int result = detail ? process_packets(image, lifetime_detail) : lifetime ? process_packets(image, world) :
                       scalar_mode ? process_packets(image, scalar) : process_packets(image, bounds);
    if (!FreeLibrary(module)) return 8;
    return result;
}
