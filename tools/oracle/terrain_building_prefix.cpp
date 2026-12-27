// Terrain.dll +324d0 through the resource-open boundary. The fixture replaces
// allocation, deletion, vector call boundaries and +32820, which throws to
// exercise the original MSVC unwind map. It never runs the resource loader.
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
constexpr Word Owner = 0x10000, First = 0x20000, Image = 0x10000000;
constexpr std::size_t OwnerWords = 0x118 / 4, BlockWords = 0xe8 / 4;
using Block = std::array<Word, BlockWords>;
struct Request { Word nulls, fail_alloc, fail_vector, existing, stack_byte; };
struct Event { Word kind, site, value; };
struct Snapshot {
    Word count, list;
    std::array<Word, OwnerWords> owner;
    std::array<Block, 11> blocks;
};
struct Reply {
    Word outcome, count, list;
    std::array<Word, OwnerWords> owner;
    std::array<Block, 11> blocks;
    Word events;
    std::array<Event, 32> log;
    Word live_valid;
    Snapshot live;
};
struct Failure { Word code; };
static_assert(sizeof(Request) == 20 && sizeof(Reply) == 1519 * 4);

static BYTE* image;
static std::array<Word, OwnerWords> owner;
static std::array<Block, 11> blocks;
static std::array<Word, 11> sizes;
static Reply reply;
static Request request;
static Word allocations, vectors;
static Word fault;
static const char resource_path[] = "building";
using Vector = Word (__stdcall*)(void*, Word, Word, Word);

static void check(bool value) { if (!value) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word normalized(Word value) {
    if (value >= ptr(owner.data()) && value < ptr(owner.data()) + sizeof(owner))
        return Owner + value - ptr(owner.data());
    for (Word i = 0; i < blocks.size(); ++i) {
        const Word start = ptr(blocks[i].data());
        if (value >= start && value < start + sizeof(Block)) return First + i * 0x1000 + value - start;
    }
    if (value >= ptr(image) && value < ptr(image) + 0x100000) return Image + value - ptr(image);
    return value;
}
static void event(Word kind, Word site, Word value) {
    check(reply.events < reply.log.size());
    reply.log[reply.events++] = {kind, site, value};
}
static Snapshot capture() {
    Snapshot result;
    result.count = *reinterpret_cast<Word*>(image + 0x72694);
    result.list = normalized(*reinterpret_cast<Word*>(image + 0x72698));
    for (std::size_t i = 0; i < owner.size(); ++i) result.owner[i] = normalized(owner[i]);
    for (std::size_t i = 0; i < blocks.size(); ++i)
        for (std::size_t j = 0; j < BlockWords; ++j) result.blocks[i][j] = normalized(blocks[i][j]);
    return result;
}
__declspec(noinline) static void* __cdecl allocate(Word size) {
    // _ReturnAddress must be evaluated in this function.
    const Word caller = ptr(_ReturnAddress()) - ptr(image) - 5;
    const Word index = allocations++;
    check(index < 10 && size <= 0xe8);
    if (index == 0) {
        auto* return_slot = static_cast<BYTE*>(_AddressOfReturnAddress());
        // Two 0x28 allocation arguments remain on the stack at +32730.
        return_slot[0x2b] = static_cast<BYTE>(request.stack_byte);
    }
    event(1, caller, size);
    if (request.fail_alloc == index) throw Failure{0x100 + index};
    if (request.nulls & (1u << index)) return nullptr;
    sizes[index] = size;
    return blocks[index].data();
}
__declspec(noinline) static void __cdecl release(void* block) {
    const Word caller = ptr(_ReturnAddress()) - ptr(image) - 5;
    event(2, caller, normalized(ptr(block)));
    bool found = block == nullptr;
    for (auto& b : blocks) if (block == b.data()) found = true;
    check(found); // Keep the storage for the final snapshot.
}
__declspec(noinline) static Word __stdcall vector(void* start, Word stride, Word count, Word init) {
    const Word caller = ptr(_ReturnAddress()) - ptr(image) - 5;
    check(stride == 8 && count == 10 && init == ptr(image + 0x379b0));
    event(3, caller, normalized(ptr(start)));
    const Word index = vectors++;
    if (request.fail_vector == index) throw Failure{0x200 + index};
    return reinterpret_cast<Vector>(image + 0x1330)(start, stride, count, init);
}
__declspec(noinline) static void __cdecl stop(const char* path) {
    check(path == resource_path && ptr(_ReturnAddress()) == ptr(image + 0x32825));
    event(4, 0x32820, 0x30000);
    reply.live = capture();
    reply.live_valid = 1;
    throw Failure{0xff};
}

static void redirect(Word offset, Word target, const void* replacement) {
    BYTE* call = image + offset;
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

// Enter the original constructor with its ECX owner and four stack words.
static __declspec(naked) void invoke(Word, Word, Word, Word) {
    __asm {
        mov eax, [esp + 4]
        mov edx, [esp + 8]
        push 0
        push dword ptr [esp + 16]
        push 0
        push offset resource_path
        mov ecx, edx
        call eax
        ret
    }
}

static int access_filter(EXCEPTION_POINTERS* info) {
    const auto* record = info->ExceptionRecord;
    if (record->ExceptionCode != EXCEPTION_ACCESS_VIOLATION)
        return EXCEPTION_CONTINUE_SEARCH;
    check(record->NumberParameters == 2 && record->ExceptionInformation[0] == 1 &&
          record->ExceptionInformation[1] == 4);
    fault = ptr(record->ExceptionAddress) - ptr(image);
    return EXCEPTION_EXECUTE_HANDLER;
}

static void guarded_invoke(Word function, Word object, Word outer, Word byte) {
    __try {
        invoke(function, object, outer, byte);
        check(false);
    } __except (access_filter(GetExceptionInformation())) {
        // An allocation returning null faults at the original store.
    }
}

static void run() {
    check(request.nulls <= 1023 && request.existing <= 1 && request.stack_byte <= 255);
    owner.fill(0xcccccccc);
    sizes.fill(0);
    for (auto& block : blocks) block.fill(0xbaadf00d);
    auto* count = reinterpret_cast<Word*>(image + 0x72694);
    auto* head = reinterpret_cast<Word*>(image + 0x72698);
    *count = request.existing;
    *head = 0;
    if (request.existing) {
        auto& old = blocks[10];
        old[0] = old[2] = ptr(old.data());
        old[1] = 0;
        old[8] = 1;
        *head = ptr(old.data());
    }
    reply = {};
    allocations = vectors = fault = 0;
    try {
        guarded_invoke(ptr(image + 0x324d0), ptr(owner.data()), 0x33445566, request.stack_byte);
        check(fault != 0);
        reply.outcome = 0x30000000 | fault;
    } catch (const Failure& failure) {
        reply.outcome = failure.code;
    }
    const auto final = capture();
    reply.count = final.count;
    reply.list = final.list;
    reply.owner = final.owner;
    reply.blocks = final.blocks;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xaf,0x87,0xd1,0xb2,0xe7,0x28,0xa0,0xbe,0x73,0xc5,0x2b,0xe3,0xb4,0x4c,0xc1,0x96,
        0xab,0x46,0xda,0x77,0x99,0xf2,0x5a,0x15,0xd4,0x0f,0x8c,0x9b,0x0b,0x42,0x5e,0xad};
    std::vector<wchar_t> path;
    HANDLE file = open_gog_image(argv[1], 499712, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = reinterpret_cast<BYTE*>(module);
    for (Word offset : {0x3251du,0x32581u,0x325d8u,0x3262cu,0x32676u,0x326b1u,0x326f8u,0x32719u,0x3276du,0x327beu})
        redirect(offset, 0x57f14, allocate);
    for (Word offset : {0x630e7u,0x63103u,0x6311fu,0x2cc97u,0x327aeu,0x3323du,0x33268u})
        redirect(offset, 0x579c0, release);
    for (Word offset : {0x3254du,0x325abu,0x32602u}) redirect(offset, 0x1330, vector);
    redirect(0x32820, 0x5483c, stop);
    check(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    for (;;) {
        const auto size = std::fread(&request, 1, sizeof(request), stdin);
        if (size == 0 && std::feof(stdin)) return 0;
        if (size != sizeof(request)) return 5;
        run();
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 6;
    }
}
