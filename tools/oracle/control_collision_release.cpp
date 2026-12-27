// Control.dll collision object lifecycle, using the actual factory and QI28.
#include "gog_animesh.h"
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
static_assert(sizeof(void*) == 4);
static constexpr Word BankBase = 0x21000000, ImageBase = 0x10000000;
static constexpr Word BankCount = 12, BankWords = 0x68 / 4, MaxEvents = 10;
static constexpr Word HandlerTarget = 0x70000018;
static constexpr Word AllocSites[] = {0x32602, 0x1f30a, 0x1f348, 0x1f370, 0x1f3a2, 0x1f414};
static constexpr Word DeleteSites[] = {0x1f48d, 0x1f4a4, 0x1f4b7, 0x1f4d3, 0x1f460, 0x1f6c1, 0x1f6d1};
static constexpr Word Globals[] = {0x46c18, 0x46c1c, 0x46c20, 0x46c24, 0x46c28, 0x46d08, 0x46d0c, 0x46d10};
using Bank = std::array<Word, BankWords>;
using Banks = std::array<Bank, BankCount>;
struct BankPage { Bank words; BYTE padding[0x1000 - sizeof(Bank)]; };
struct Request { Word mode, kind, flags, layout, mutation, scene, seed; std::array<Word, 8> globals; };
struct Event { Word type, site, receiver, table, target, argument; Banks banks; };
struct Reply {
    Word result, fault_rva, fault_address, fault_write, events, fp_unchanged;
    std::array<Event, MaxEvents> log;
    Banks banks;
};
static_assert(sizeof(BankPage) == 0x1000 && sizeof(Request) == 60);
static_assert(sizeof(Reply) == (6 + MaxEvents * (6 + BankCount * BankWords) + BankCount * BankWords) * 4);

static BYTE* control;
static BankPage* banks;
static Request request;
static Reply reply;
static Word allocations, native_holder;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word bank(Word n) { return BankBase + n * 0x1000; }
static Word image(Word rva) { return ptr(control) + rva; }
static Word normalize(Word b, Word w, Word v) {
    if (b == 0 && w == 0 && v == image(0x3c2fc)) return ImageBase + 0x3c2fc;
    if (b == 0 && w == 1 && v == image(0x3c2f4)) return ImageBase + 0x3c2f4;
    if ((b == native_holder || b == 9) && w == 0 && v == image(0x3c2f0)) return ImageBase + 0x3c2f0;
    if (b == 5 && w == 6) return HandlerTarget;
    return v;
}
static Banks snapshot() {
    Banks result{};
    for (Word b = 0; b < BankCount; ++b)
        for (Word w = 0; w < BankWords; ++w) result[b][w] = normalize(b, w, banks[b].words[w]);
    return result;
}
static void event(Word type, Word site, Word receiver, Word table, Word target, Word argument) {
    check(reply.events < MaxEvents);
    Event& e = reply.log[reply.events++];
    e.type = type; e.site = site; e.receiver = receiver; e.table = table; e.target = target; e.argument = argument;
    e.banks = snapshot();
}
static void mutate(Word site) {
    Bank& object = banks[0].words;
    if (request.mutation == 1 && site == 0x1feb1) {
        object[0x1c / 4] = bank(7); object[0x24 / 4] ^= 0x55aa55aa; object[0x54 / 4] = bank(8);
    }
    if (request.mutation == 2 && site == 0x1f48d) object[0x64 / 4] = bank(6);
    if (request.mutation == 3 && site == 0x1f4a4) object[0x64 / 4] = bank(6);
    if (request.mutation == 4 && site == 0x1f4a4) object[0x64 / 4] = 0;
    if (request.mutation == 5 && site == 0x1f4b7) object[0x64 / 4] = 0;
    if (request.mutation == 6 && site == 0x1f4cd) object[0x64 / 4] = bank(6);
    if (request.mutation == 7 && site == 0x1f6c1) banks[9].words[1] = bank(11);
    if (request.mutation == 8 && site == 0x1f4a4 && object[0x64 / 4] != 0)
        reinterpret_cast<Word*>(object[0x64 / 4])[2] = bank(11);
    if (request.mutation == 9 && site == 0x1f4d3) object[0x64 / 4] = 0;
    if (request.mutation == 10 && site == 0x1f4cd) object[0x64 / 4] = 0;
}
static __declspec(noinline) Word __cdecl allocate(Word size) {
    const Word site = ptr(_ReturnAddress()) - ptr(control) - 5;
    check(allocations < 4 && size <= 0x68);
    const Word b = allocations++;
    if (site == 0x1f414) native_holder = b;
    return bank(b);
}
static __declspec(noinline) Word __cdecl traced_delete(Word address) {
    const Word site = ptr(_ReturnAddress()) - ptr(control) - 5;
    event(2, site, address, 0, 0, 0);
    mutate(site);
    return 0xd0000000u | site;
}
static Word __stdcall notify(Word receiver, Word argument) {
    event(1, 0x1feb1, receiver, bank(5), HandlerTarget, argument);
    mutate(0x1feb1);
    return 0xc0010000u;
}
using Destroy = Word (__thiscall *)(BYTE*, Word);
static Word __fastcall holder_release(BYTE* receiver, Word, Word flags) {
    event(3, 0x1f4cd, ptr(receiver), ImageBase + 0x3c2f0, ImageBase + 0x1f6b0, flags);
    const Word result = reinterpret_cast<Destroy>(control + 0x1f6b0)(receiver, flags);
    mutate(0x1f4cd);
    return result;
}
struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch patch_call(Word site, Word old_target, Word new_target) {
    BYTE* at = control + site;
    Patch saved{at, {}};
    Word rel;
    std::memcpy(saved.old.data(), at, 5);
    std::memcpy(&rel, at + 1, 4);
    check(at[0] == 0xe8 && ptr(at + 5) + rel == image(old_target));
    DWORD old, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    rel = new_target - ptr(at + 5);
    std::memcpy(at + 1, &rel, 4);
    check(VirtualProtect(at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    return saved;
}
static void restore_call(const Patch& p) {
    DWORD old, ignored;
    check(VirtualProtect(p.at, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    std::memcpy(p.at, p.old.data(), 5);
    check(VirtualProtect(p.at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p.at, 5) != 0);
}
static int capture(EXCEPTION_POINTERS* p) {
    const auto* e = p->ExceptionRecord;
    if (e->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || e->NumberParameters < 2 ||
        ptr(e->ExceptionAddress) < ptr(control) || ptr(e->ExceptionAddress) >= image(0x49000))
        return EXCEPTION_CONTINUE_SEARCH;
    reply.fault_rva = ptr(e->ExceptionAddress) - ptr(control);
    reply.fault_address = static_cast<Word>(e->ExceptionInformation[1]);
    reply.fault_write = static_cast<Word>(e->ExceptionInformation[0]);
    return EXCEPTION_EXECUTE_HANDLER;
}
static Word invoke(BYTE* object, BYTE* nested) {
    using Release = Word (__thiscall *)(BYTE*);
    __try {
        switch (request.mode) {
        case 0: return reinterpret_cast<Release>(control + 0x1cdf0)(object);
        case 1: return reinterpret_cast<Destroy>(control + 0x1f450)(object, request.flags);
        case 2: return reinterpret_cast<Release>(control + 0x1f470)(object);
        case 3: return reinterpret_cast<Release>(control + 0x1fea0)(object);
        case 4: return reinterpret_cast<Destroy>(control + 0x1f6b0)(nested, request.flags);
        case 5: return reinterpret_cast<Release>(control + 0x1cdf0)(nullptr);
        default: std::abort();
        }
    } __except (capture(GetExceptionInformation())) { return 0; }
}
static bool same_fp(const BYTE* a, const BYTE* b) {
    if (std::memcmp(a, b, 5) || std::memcmp(a + 24, b + 24, 4)) return false;
    for (size_t i = 0; i < 8; ++i)
        if (std::memcmp(a + 32 + i * 16, b + 32 + i * 16, 10)) return false;
    return true;
}
static void run() {
    check(request.mode <= 5 && request.layout < 64 && request.mutation <= 10);
    reply = {}; allocations = 0; native_holder = 0xffffffff;
    for (Word i = 0; i < 8; ++i) check(request.globals[i] == *reinterpret_cast<Word*>(control + Globals[i]));
    for (Word b = 0; b < BankCount; ++b)
        for (Word w = 0; w < BankWords; ++w) banks[b].words[w] = request.seed + (b * BankWords + w) * 0x9e3779b9u;
    using Create = BYTE* (__stdcall *)(Word, Word);
    BYTE* secondary = reinterpret_cast<Create>(control + 0x32600)(request.scene, request.kind);
    check(ptr(secondary) == bank(0) + 4);
    using Query = Word (__fastcall *)(BYTE*, Word, Word*);
    Word primary = 0;
    const Word table = *reinterpret_cast<Word*>(secondary);
    check(table == image(0x3c2f4));
    check(reinterpret_cast<Query>(*reinterpret_cast<Word*>(table))(secondary, 0x28, &primary) == 1);
    check(primary == bank(0));
    const Word primary_table = *reinterpret_cast<Word*>(primary);
    check(primary_table == image(0x3c2fc) && *reinterpret_cast<Word*>(primary_table + 0x20) == image(0x1f450));
    Bank& object = banks[0].words;
    object[0x1c / 4] = request.layout & 1 ? bank(4) : 0;
    object[0x24 / 4] = request.scene;
    banks[4].words[0] = bank(5);
    banks[5].words[6] = ptr(reinterpret_cast<const void*>(notify));
    banks[6].words[0] = 0;
    banks[6].words[1] = request.layout & 4 ? bank(7) : 0;
    banks[6].words[2] = request.layout & 8 ? bank(8) : 0;
    banks[6].words[3] = request.layout & 16 ? bank(9) : 0;
    banks[9].words[0] = image(0x3c2f0);
    banks[9].words[1] = request.layout & 32 ? bank(10) : 0;
    if (request.layout & 2) object[0x64 / 4] = bank(6);
    alignas(16) BYTE before[512]{}, after[512]{};
    __asm fxsave before
    reply.result = invoke(reinterpret_cast<BYTE*>(primary), reinterpret_cast<BYTE*>(bank(9)));
    __asm fxsave after
    reply.fp_unchanged = same_fp(before, after);
    reply.banks = snapshot();
    // A direct destructor returns its original pointer. Other results are scalars.
    if (!reply.fault_rva && (request.mode == 1 || request.mode == 4))
        check(reply.result == (request.mode == 1 ? bank(0) : bank(9)));
}
int wmain(int argc, wchar_t** argv) {
    if (argc < 2 || argc > 3 || !load_gog_animesh_image(argv[1])) return 2;
    control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    if (argc == 3) {
        if (std::wcscmp(argv[2], L"--globals")) return 4;
        for (Word rva : Globals) check(std::fwrite(control + rva, 4, 1, stdout) == 1);
        return std::fflush(stdout) ? 5 : 0;
    }
    void* arena = VirtualAlloc(reinterpret_cast<void*>(BankBase), BankCount * 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if (ptr(arena) != BankBase) return 4;
    banks = static_cast<BankPage*>(arena);
    std::array<Patch, std::size(AllocSites)> alloc_patches{};
    std::array<Patch, std::size(DeleteSites)> delete_patches{};
    for (size_t i = 0; i < alloc_patches.size(); ++i)
        alloc_patches[i] = patch_call(AllocSites[i], 0x32ded, ptr(reinterpret_cast<const void*>(allocate)));
    for (size_t i = 0; i < delete_patches.size(); ++i)
        delete_patches[i] = patch_call(DeleteSites[i], 0x32de2, ptr(reinterpret_cast<const void*>(traced_delete)));
    Word* slot = reinterpret_cast<Word*>(control + 0x3c2f0);
    check(*slot == image(0x1f6b0));
    const Word old_slot = *slot;
    DWORD old, ignored;
    check(VirtualProtect(slot, 4, PAGE_READWRITE, &old) != 0);
    *slot = ptr(reinterpret_cast<const void*>(holder_release));
    check(VirtualProtect(slot, 4, old, &ignored) != 0);
    for (;;) {
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(request));
        run();
        check(std::fwrite(&reply, 1, sizeof(reply), stdout) == sizeof(reply));
    }
    check(VirtualProtect(slot, 4, PAGE_READWRITE, &old) != 0);
    *slot = old_slot;
    check(VirtualProtect(slot, 4, old, &ignored) != 0);
    for (const Patch& p : delete_patches) restore_call(p);
    for (const Patch& p : alloc_patches) restore_call(p);
    check(VirtualFree(arena, 0, MEM_RELEASE) != 0);
    return std::fflush(stdout) ? 5 : 0;
}
