// Control.dll +1f530 selector 0x15, reached through the real collision factory.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>
#include <intrin.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static constexpr Word Base = 0x21000000, Banks = 7, Words = 0x68 / 4, MaxEvents = 12;
static BYTE* control;
static BYTE* arena;
static Word table[8];
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word bank(Word i) { return Base + i * 0x1000; }
static Word* words(Word i) { return reinterpret_cast<Word*>(bank(i)); }
static void check(bool ok) { if (!ok) std::abort(); }

struct Request { Word kind, initial_handler, query_mask, mutation, root_present, seed; };
struct Event { Word kind, site, receiver, arg0, arg1, handler, argument, holder; };
struct Reply {
    Word result, fault_rva, fault_address, fault_write, count;
    std::array<Event, MaxEvents> events;
    std::array<std::array<Word, Words>, Banks> banks;
};
static Request request;
static Reply reply;
static void event(Word kind, Word site, Word receiver, Word a = 0, Word b = 0) {
    check(reply.count < MaxEvents);
    reply.events[reply.count++] = {kind, site, receiver, a, b, words(0)[7], words(0)[9], words(0)[25]};
}
static Word __cdecl allocate(Word size) {
    check(size == 0x68 && ptr(_ReturnAddress()) == ptr(control + 0x32607));
    return bank(0);
}
static Word __stdcall next(Word receiver) {
    event(1, receiver == bank(2) ? 0x1fe4b : 0x1fe6a, receiver);
    if (receiver == bank(2)) return bank(3);
    if (receiver == bank(3)) return bank(4);
    check(receiver == bank(4));
    return 0;
}
static Word __fastcall query(BYTE* receiver, Word iid, Word* output) {
    check(iid == 0x203 && output == words(0) + 7);
    event(2, 0x1fe61, ptr(receiver), iid, ptr(output));
    const Word bit = ptr(receiver) == bank(3) ? 1 : 2;
    check(ptr(receiver) == bank(3) || ptr(receiver) == bank(4));
    if (request.mutation & 2) words(0)[3] = bank(6);
    if (request.mutation & 16) words(0)[25] = bank(3);
    if (!(request.query_mask & bit)) return 0;
    *output = request.mutation & 4 ? 0 : bank(5);
    return request.mutation & 32 ? 0xdeadbeefu : 1;
}
static Word __stdcall notify(Word receiver, Word argument) {
    event(3, 0x1feb1, receiver, argument);
    if (request.mutation & 1) { words(0)[7] = bank(6); words(0)[9] ^= 0x55aa55aa; }
    return 0xc0010000;
}
static Word __stdcall attach(Word receiver, Word kind, Word holder) {
    event(4, 0x1fe93, receiver, kind, holder);
    if (request.mutation & 8) words(0)[7] = bank(6);
    return 0xc0040000;
}
struct Patch { BYTE* at; BYTE bytes[5]; };
static Patch patch() {
    BYTE* at = control + 0x32602;
    Patch saved{at, {}};
    std::memcpy(saved.bytes, at, 5);
    Word rel;
    std::memcpy(&rel, at + 1, 4);
    check(at[0] == 0xe8 && ptr(at + 5) + rel == ptr(control + 0x32ded));
    DWORD old, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    rel = ptr(reinterpret_cast<const void*>(allocate)) - ptr(at + 5);
    std::memcpy(at + 1, &rel, 4);
    check(VirtualProtect(at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    return saved;
}
static void restore(const Patch& saved) {
    DWORD old, ignored;
    check(VirtualProtect(saved.at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(saved.at, saved.bytes, 5);
    check(VirtualProtect(saved.at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), saved.at, 5) != 0);
}
static int capture(EXCEPTION_POINTERS* p) {
    const auto* e = p->ExceptionRecord;
    if (e->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || e->NumberParameters < 2 ||
        ptr(e->ExceptionAddress) < ptr(control) || ptr(e->ExceptionAddress) >= ptr(control + 0x49000))
        return EXCEPTION_CONTINUE_SEARCH;
    reply.fault_rva = ptr(e->ExceptionAddress) - ptr(control);
    reply.fault_address = static_cast<Word>(e->ExceptionInformation[1]);
    reply.fault_write = static_cast<Word>(e->ExceptionInformation[0]);
    return EXCEPTION_EXECUTE_HANDLER;
}
static Word invoke(Word primary) {
    using EventFn = Word (__fastcall *)(BYTE*, Word, Word*);
    __try {
        const Word vtable = *reinterpret_cast<Word*>(primary);
        const Word target = *reinterpret_cast<Word*>(vtable + 8);
        check(target == ptr(control + 0x1f530));
        return reinterpret_cast<EventFn>(target)(reinterpret_cast<BYTE*>(primary), 0x15, words(1));
    } __except (capture(GetExceptionInformation())) { return 0; }
}
static bool same_fp(const BYTE* a, const BYTE* b) {
    if (std::memcmp(a, b, 5) || std::memcmp(a + 24, b + 24, 4)) return false;
    for (size_t i = 0; i < 8; ++i)
        if (std::memcmp(a + 32 + i * 16, b + 32 + i * 16, 10)) return false;
    return true;
}
static void run() {
    reply = {};
    for (Word b = 0; b < Banks; ++b)
        for (Word w = 0; w < Words; ++w)
            words(b)[w] = request.seed + (b * Words + w) * 0x9e3779b9u;
    using Create = BYTE* (__stdcall *)(Word, Word);
    BYTE* secondary = reinterpret_cast<Create>(control + 0x32600)(0, 0);
    check(ptr(secondary) == bank(0) + 4);
    using Query = Word (__fastcall *)(BYTE*, Word, Word*);
    const Word secondary_table = *reinterpret_cast<Word*>(secondary);
    Word primary = 0;
    check(reinterpret_cast<Query>(*reinterpret_cast<Word*>(secondary_table))(secondary, 0x28, &primary) == 1);
    check(primary == bank(0));
    words(0)[3] = request.root_present ? bank(2) : 0;
    words(0)[7] = request.initial_handler ? bank(5) : 0;
    words(0)[8] = 0x12345678;
    words(0)[9] = request.seed;
    words(0)[25] = bank(6);
    words(1)[0] = request.kind;
    for (Word i = 2; i <= 6; ++i) words(i)[0] = ptr(table);
    alignas(16) BYTE before[512]{}, after[512]{};
    __asm fxsave before
    reply.result = invoke(primary);
    __asm fxsave after
    check(same_fp(before, after));
    for (Word b = 0; b < Banks; ++b)
        std::memcpy(reply.banks[b].data(), words(b), Words * 4);
    reply.banks[0][0] = reply.banks[0][0] - ptr(control) + 0x10000000;
    reply.banks[0][1] = reply.banks[0][1] - ptr(control) + 0x10000000;
    for (Word b = 2; b <= 6; ++b) {
        check(reply.banks[b][0] == ptr(table));
        reply.banks[b][0] = bank(7);
    }
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    arena = static_cast<BYTE*>(VirtualAlloc(reinterpret_cast<void*>(Base), 7 * 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (ptr(arena) != Base) return 4;
    table[0] = ptr(reinterpret_cast<const void*>(query));
    table[3] = ptr(reinterpret_cast<const void*>(next));
    table[5] = ptr(reinterpret_cast<const void*>(attach));
    table[6] = ptr(reinterpret_cast<const void*>(notify));
    const Patch saved = patch();
    for (;;) {
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(request));
        run();
        check(std::fwrite(&reply, sizeof(reply), 1, stdout) == 1);
    }
    restore(saved);
    check(VirtualFree(arena, 0, MEM_RELEASE) != 0);
    return std::fflush(stdout) ? 5 : 0;
}
