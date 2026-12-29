// GOG Terrain bounds and GetWorld lifetime through the normal x86 loader.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <bit>
#include <string>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static constexpr Word Owner = 0x05100000;
static constexpr Word Buffer = 0x05110000;
static constexpr Word Interface = Owner + 0x138;
static constexpr Word ImageBase = 0x10000000;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool condition);
static Word heap_membership(Word address);

// Private-process call-site interposition. Only the two allocator calls and
// the GetQueue call in GetWorld are redirected; the original code is retained.
using Allocate = Word (__cdecl*)(Word);
using Queue = Word (__cdecl*)();
static Allocate real_allocate;
static Queue real_queue;
static Word failure_index, allocation_count, queue_calls;
static std::array<Word, 2> allocation_sizes;

static Word __cdecl allocate_probe(Word size) {
    check(allocation_count < allocation_sizes.size());
    allocation_sizes[allocation_count++] = size;
    return allocation_count == failure_index ? 0 : real_allocate(size);
}

static Word __cdecl queue_probe() {
    ++queue_calls;
    return real_queue();
}

static void check(bool condition) { if (!condition) std::abort(); }

static void redirect_call(BYTE* image, Word rva, Word expected, Word replacement) {
    check(image[rva] == 0xe8);
    BYTE* const displacement = image + rva + 1;
    Word previous{};
    std::memcpy(&previous, displacement, sizeof(previous));
    const Word next = ptr(image + rva + 5);
    check(next + previous == expected);
    DWORD old{}, ignored{};
    check(VirtualProtect(displacement, sizeof(Word), PAGE_EXECUTE_READWRITE, &old) != 0);
    const Word updated = replacement - next;
    std::memcpy(displacement, &updated, sizeof(updated));
    check(VirtualProtect(displacement, sizeof(Word), old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), image + rva, 5) != 0);
}

struct QueueFixture {
    HMODULE net{}, world{};
    Word* net_owner{};
    Word* queue{};
};

static HMODULE load_sibling(const wchar_t* terrain_path, const wchar_t* name, DWORD size,
                            const std::array<BYTE, 32>& sha) {
    std::wstring path(terrain_path);
    const auto slash = path.find_last_of(L"\\/");
    check(slash != std::wstring::npos);
    path.replace(slash + 1, std::wstring::npos, name);
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(path.c_str(), size, sha, absolute);
    check(file != nullptr);
    const HMODULE result = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    check(result != nullptr);
    return result;
}

static QueueFixture start_queue(const wchar_t* terrain_path) {
    constexpr std::array<BYTE, 32> net_sha = {
        0x91,0x93,0xe9,0x43,0x60,0x64,0xb0,0xb3,0x04,0x4f,0x7e,0x5f,0x22,0xb9,0x85,0xe1,
        0x96,0xe5,0xec,0x96,0xd0,0xfa,0x87,0x3e,0x82,0xd5,0x6b,0x35,0xec,0x32,0xfa,0xad};
    constexpr std::array<BYTE, 32> world_sha = {
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e};
    QueueFixture fixture{};
    fixture.net = load_sibling(terrain_path, L"Net.dll", 94208, net_sha);
    fixture.world = load_sibling(terrain_path, L"World3D.dll", 208896, world_sha);
    using CreateNet = Word* (__stdcall*)(Word, Word);
    using SetupNet = Word (__thiscall*)(Word*, Word, Word, Word, Word);
    using CreateQueue = Word* (__cdecl*)();
    const auto create_net = reinterpret_cast<CreateNet>(GetProcAddress(fixture.net, "CreateNetworkInstance"));
    const auto create_queue = reinterpret_cast<CreateQueue>(GetProcAddress(fixture.world, "CreateQueue"));
    real_queue = reinterpret_cast<Queue>(GetProcAddress(fixture.world, "GetQueue"));
    check(reinterpret_cast<Word>(create_net) == ptr(fixture.net) + 0x7820);
    check(reinterpret_cast<Word>(create_queue) == ptr(fixture.world) + 0x51f0);
    check(reinterpret_cast<Word>(real_queue) == ptr(fixture.world) + 0x5230 && real_queue() == 0);
    fixture.net_owner = create_net(0, 0);
    check(fixture.net_owner && fixture.net_owner[0] == ptr(fixture.net) + 0xe6d8);
    const auto* table = reinterpret_cast<const Word*>(fixture.net_owner[0]);
    check(table[1] == ptr(fixture.net) + 0x4d90 && table[2] == ptr(fixture.net) + 0x4ad0);
    check(reinterpret_cast<SetupNet>(table[2])(fixture.net_owner, 0, 0, 0, 0) == ptr(fixture.net_owner) + 16);
    fixture.queue = create_queue();
    check(fixture.queue && real_queue() == ptr(fixture.queue));
    check(fixture.queue[0] == ptr(fixture.world) + 0x20a18 && fixture.queue[3] == ptr(fixture.net_owner));
    return fixture;
}

static void stop_queue(const QueueFixture& fixture) {
    using Release = Word (__fastcall*)(Word*);
    const auto* queue_table = reinterpret_cast<const Word*>(fixture.queue[0]);
    const auto* net_table = reinterpret_cast<const Word*>(fixture.net_owner[0]);
    check(queue_table[1] == ptr(fixture.world) + 0x5550);
    check(reinterpret_cast<Release>(queue_table[1])(fixture.queue) == 0 && real_queue() == 0);
    (void)reinterpret_cast<Release>(net_table[1])(fixture.net_owner);
    check(FreeLibrary(fixture.world) && FreeLibrary(fixture.net));
}

struct ProbeReply {
    Word allocations, size0, size1, queue_calls, owner_present, cached_same;
    Word published_same, initialized, storage_present, queue_matches, scalar;
    Word release_eax, flag_after, slot_retained, owner_freed, storage_freed;
};
static_assert(sizeof(ProbeReply) == 64);

static bool getworld_probe(const BYTE* image, const Word& failure, ProbeReply& out) {
    if (failure > 2) return false;
    using GetWorld = Word* (__cdecl*)();
    using Release = Word (__fastcall*)(Word*);
    const auto get = reinterpret_cast<GetWorld>(image + 0x166a0);
    const auto release = reinterpret_cast<Release>(image + 0x167d0);
    const auto* slot = reinterpret_cast<const Word*>(image + 0x71a80);
    const auto* flag = reinterpret_cast<const Word*>(image + 0x71a84);
    check(*flag == 0 && real_queue() != 0);
    failure_index = failure;
    allocation_count = queue_calls = 0;
    allocation_sizes.fill(0);
    Word* const owner = get();
    const Word storage = owner ? owner[0x88 / 4] : 0;
    out.cached_same = get() == owner;
    out.allocations = allocation_count;
    out.size0 = allocation_sizes[0];
    out.size1 = allocation_sizes[1];
    out.queue_calls = queue_calls;
    out.owner_present = owner != nullptr;
    out.published_same = *slot == ptr(owner);
    out.initialized = *flag;
    out.storage_present = storage != 0;
    out.queue_matches = owner && owner[2] == real_queue();
    out.scalar = owner ? owner[3] : 0;
    const Word former = ptr(owner);
    const Word owner_busy = owner ? heap_membership(former) : 0;
    const Word storage_busy = storage ? heap_membership(storage) : 0;
    out.release_eax = release(owner);
    out.flag_after = *flag;
    out.slot_retained = *slot == former;
    out.owner_freed = owner_busy && !heap_membership(former);
    out.storage_freed = storage_busy && !heap_membership(storage);
    return true;
}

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
    const bool probe = std::wcscmp(argv[2], L"--getworld-probe-stdio") == 0;
    const bool scalar_mode = std::wcscmp(argv[2], L"--scalar-stdio") == 0;
    if (!lifetime && !detail && !probe && !scalar_mode && std::wcscmp(argv[2], L"--bounds-stdio") != 0) return 2;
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
    if (probe) {
        auto* writable = const_cast<BYTE*>(image);
        const auto fixture = start_queue(argv[1]);
        real_allocate = reinterpret_cast<Allocate>(writable + 0x57f14);
        check(image[0x5487e] == 0xff && image[0x5487f] == 0x25);
        check(*reinterpret_cast<const Word*>(image + 0x64140) == reinterpret_cast<Word>(real_queue));
        const Word alloc = reinterpret_cast<Word>(real_allocate);
        const Word queue = ptr(image + 0x5487e);
        redirect_call(writable, 0x166b5, alloc, reinterpret_cast<Word>(&allocate_probe));
        redirect_call(writable, 0x166f9, alloc, reinterpret_cast<Word>(&allocate_probe));
        redirect_call(writable, 0x16728, queue, reinterpret_cast<Word>(&queue_probe));
        const int result = process_packets(image, getworld_probe);
        redirect_call(writable, 0x16728, reinterpret_cast<Word>(&queue_probe), queue);
        redirect_call(writable, 0x166f9, reinterpret_cast<Word>(&allocate_probe), alloc);
        redirect_call(writable, 0x166b5, reinterpret_cast<Word>(&allocate_probe), alloc);
        stop_queue(fixture);
        if (!FreeLibrary(module)) return 8;
        return result;
    }
    const int result = detail ? process_packets(image, lifetime_detail) : lifetime ? process_packets(image, world) :
                       scalar_mode ? process_packets(image, scalar) : process_packets(image, bounds);
    if (!FreeLibrary(module)) return 8;
    return result;
}
