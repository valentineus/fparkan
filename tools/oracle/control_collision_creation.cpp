// Control.dll +32600, +1f290 and the returned secondary interface query.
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
static constexpr Word BankWords = 0x68 / 4, BankCount = 5, MaxCalls = 4;
static constexpr Word Sites[] = {0x32602, 0x1f30a, 0x1f348, 0x1f370, 0x1f3a2, 0x1f414};
static constexpr Word Globals[] = {0x46c18, 0x46c1c, 0x46c20, 0x46c24, 0x46c28, 0x46d08, 0x46d0c, 0x46d10};
using Bank = std::array<Word, BankWords>;
using Banks = std::array<Bank, BankCount>;
struct BankPage { Bank words; BYTE padding[0x1000 - sizeof(Bank)]; };
static_assert(sizeof(BankPage) == 0x1000);
struct Request { Word mode, kind, fail_mask, scene, seed; std::array<Word, 8> globals; };
struct Event { Word site, size, result; Banks banks; };
struct Reply {
    Word result, query_result, query_out, fault_rva, fault_address, fault_write, calls, fp_unchanged;
    std::array<Event, MaxCalls> events;
    Banks banks;
};
static_assert(sizeof(Request) == 13 * 4 && sizeof(Reply) == (8 + 4 * 133 + 130) * 4);

static BYTE* control;
static BankPage* banks;
static Request request;
static Reply reply;
static std::array<Word, MaxCalls> allocation_sites;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word bank_address(Word n) { return BankBase + n * 0x1000; }
static Word normalize(Word bank, Word word, Word value) {
    const Word primary = request.mode == 0 ? 0 : 1;
    if (bank == primary && word == 0 && value == ptr(control) + 0x3c2fc) return ImageBase + 0x3c2fc;
    if (bank == primary && word == 1 && value == ptr(control) + 0x3c2f4) return ImageBase + 0x3c2f4;
    if (bank && allocation_sites[bank - 1] == 0x1f414 && word == 0 && value == ptr(control) + 0x3c2f0)
        return ImageBase + 0x3c2f0;
    return value;
}
static Banks snapshot() {
    Banks result{};
    for (Word b = 0; b < BankCount; ++b)
        for (Word w = 0; w < BankWords; ++w) result[b][w] = normalize(b, w, banks[b].words[w]);
    return result;
}
static __declspec(noinline) Word __cdecl allocate(Word size) {
    const Word n = reply.calls++;
    check(n < MaxCalls);
    const Word site = ptr(_ReturnAddress()) - ptr(control) - 5;
    allocation_sites[n] = site;
    Event& event = reply.events[n];
    event.site = site;
    event.size = size;
    event.result = (request.fail_mask & (1u << n)) ? 0 : bank_address(n + 1);
    event.banks = snapshot();
    return event.result;
}
struct Patch { BYTE* at; std::array<BYTE, 5> old; };
static Patch patch(Word site) {
    BYTE* at = control + site;
    Patch saved{at, {}};
    Word rel;
    std::memcpy(saved.old.data(), at, 5);
    std::memcpy(&rel, at + 1, 4);
    check(at[0] == 0xe8 && ptr(at + 5) + rel == ptr(control) + 0x32ded);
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
    std::memcpy(saved.at, saved.old.data(), 5);
    check(VirtualProtect(saved.at, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), saved.at, 5) != 0);
}
static int capture(EXCEPTION_POINTERS* p) {
    const auto* e = p->ExceptionRecord;
    if (e->ExceptionCode != EXCEPTION_ACCESS_VIOLATION || e->NumberParameters < 2 ||
        ptr(e->ExceptionAddress) < ptr(control) || ptr(e->ExceptionAddress) >= ptr(control) + 0x49000)
        return EXCEPTION_CONTINUE_SEARCH;
    reply.fault_rva = ptr(e->ExceptionAddress) - ptr(control);
    reply.fault_address = static_cast<Word>(e->ExceptionInformation[1]);
    reply.fault_write = static_cast<Word>(e->ExceptionInformation[0]);
    return EXCEPTION_EXECUTE_HANDLER;
}
// Keep SEH separate from C++ objects with destructors.
static Word invoke() {
    using Construct = BYTE* (__thiscall *)(BYTE*, Word, Word);
    using Create = BYTE* (__stdcall *)(Word, Word);
    __try {
        if (request.mode == 0)
            return ptr(reinterpret_cast<Construct>(control + 0x1f290)(reinterpret_cast<BYTE*>(banks), request.scene, request.kind));
        return ptr(reinterpret_cast<Create>(control + 0x32600)(request.scene, request.kind));
    } __except (capture(GetExceptionInformation())) { return 0; }
}
static bool same_fp(const BYTE* a, const BYTE* b) {
    if (std::memcmp(a, b, 5) || std::memcmp(a + 24, b + 24, 4)) return false;
    for (size_t i = 0; i < 8; ++i)
        if (std::memcmp(a + 32 + i * 16, b + 32 + i * 16, 10)) return false;
    return true;
}
static void run() {
    check(request.mode <= 1 && request.fail_mask < 16);
    reply = {};
    allocation_sites = {};
    for (Word b = 0; b < BankCount; ++b)
        for (Word w = 0; w < BankWords; ++w) banks[b].words[w] = request.seed + (b * BankWords + w) * 0x9e3779b9u;
    for (Word i = 0; i < 8; ++i) check(request.globals[i] == *reinterpret_cast<Word*>(control + Globals[i]));
    alignas(16) BYTE before[512]{}, after[512]{};
    __asm fxsave before
    reply.result = invoke();
    if (reply.result) {
        BYTE* secondary = reinterpret_cast<BYTE*>(reply.result + (request.mode == 0 ? 4 : 0));
        using Query = Word (__fastcall *)(BYTE*, Word, Word*);
        const Word table = *reinterpret_cast<Word*>(secondary);
        reply.query_result = reinterpret_cast<Query>(*reinterpret_cast<Word*>(table))(secondary, 0x28, &reply.query_out);
    }
    __asm fxsave after
    reply.fp_unchanged = same_fp(before, after);
    reply.banks = snapshot();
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
    void* arena = VirtualAlloc(reinterpret_cast<void*>(BankBase), 0x5000, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE);
    if (ptr(arena) != BankBase) return 6;
    banks = static_cast<BankPage*>(arena);
    // Each bank begins on its own page.
    std::array<Patch, std::size(Sites)> patches{};
    for (size_t i = 0; i < patches.size(); ++i) patches[i] = patch(Sites[i]);
    for (;;) {
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        check(n == sizeof(request));
        run();
        check(std::fwrite(&reply, 1, sizeof(reply), stdout) == sizeof(reply));
    }
    for (const Patch& saved : patches) restore(saved);
    check(VirtualFree(arena, 0, MEM_RELEASE) != 0);
    return std::fflush(stdout) ? 7 : 0;
}
