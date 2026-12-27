// ArealMap.dll 0x1fa20 and its 0x02020 unwind helper. The local image's
// clock instructions and logger calls are intercepted for deterministic replay.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 10>;
using Event = std::array<Word, 4>;
using Reply = std::array<Word, 3 + 8 * 4 + 1 + 8 + 32>;
struct FpuState { Word cw, sw, tw, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(void*) == 4);
static_assert(sizeof(FpuState) == 108);
static constexpr Word Image = 0x10000000;
static constexpr Word Building = 0x3000, Object = 0x4000, Stream = 0x5000;
static constexpr Word StackA = 0x7000, StackB = 0x7400;
static std::array<Word, 1> building, object;
static std::array<Word, 13> query_table, table_a, table_b;
static std::array<Word, 4> profile_a, profile_b;
static std::array<Word, 16> stack_a, stack_b;
static std::array<Event, 8> events;
static Word image, event_count, clocks, table_choice;
static Request input;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "check at %d\n", line); std::abort(); }
}
#define CHECK(x) check((x), __LINE__)
static Word* slot() { return reinterpret_cast<Word*>(image + 0x42fcc); }
static Word profile(Word choice) {
    return choice == 0 ? 0 : choice == 1 ? ptr(profile_a.data()) : ptr(profile_b.data());
}
static Word profile_token(Word value) {
    return value == 0 ? 0 : value == ptr(profile_a.data()) ? 1 :
        value == ptr(profile_b.data()) ? 2 : (CHECK(false), 0);
}
static void event(Word kind, Word a, Word b, Word c) {
    CHECK(event_count < events.size());
    events[event_count++] = {kind, a, b, c};
}
static Word __fastcall query(void* self, Word id, Word* out) {
    CHECK(self == building.data() && id == 0x10);
    event(4, Building, id, 0);
    if (input[4] == 1) *slot() = profile(2);
    if (input[4] == 2) *slot() = 0;
    if (input[4] == 5) *slot() = profile(1);
    if (input[9] != 1) *out = ptr(object.data());
    return input[2];
}
static Word __stdcall identity(void* self) {
    CHECK(self == object.data());
    event(5, Object, 0, 0);
    if (input[4] == 3) *slot() = profile(2);
    if (input[4] == 4) { object[0] = ptr(table_b.data()); table_choice = 1; }
    return 0xfedcba98;
}
static Word update(void* self, Word argument, Word method) {
    CHECK(self == object.data() && argument == 0xffffffff);
    event(6, Object, method, argument);
    return 0xdeadbeef;
}
static Word __stdcall update_a(void* self, Word argument) { return update(self, argument, 0); }
static Word __stdcall update_b(void* self, Word argument) { return update(self, argument, 1); }
static Word __fastcall open_log(Word* logger, void*, Word level) {
    CHECK(ptr(logger) == image + 0x43420 && level == 0);
    event(2, Image + 0x43420, level, 0);
    if (input[4] == 8) *slot() = profile(2);
    return Stream;
}
static Word __fastcall text_log(Word* stream, void*, Word text) {
    CHECK(ptr(stream) == Stream && text == image + 0x3ee2c);
    event(3, Stream, Image + 0x3ee2c, 0);
    return Stream;
}
static LONG CALLBACK clock_trap(EXCEPTION_POINTERS* exception) {
    if (exception->ExceptionRecord->ExceptionCode != EXCEPTION_BREAKPOINT) return EXCEPTION_CONTINUE_SEARCH;
    const Word address = ptr(exception->ExceptionRecord->ExceptionAddress);
    if (address < image) return EXCEPTION_CONTINUE_SEARCH;
    const Word site = address - image;
    if (site != 0x1fa51 && site != 0x1faab && site != 0x1fae5 && site != 0x2030)
        return EXCEPTION_CONTINUE_SEARCH;
    CHECK(clocks < 2);
    event(1, site, 0, 0);
    if (input[4] == 6 && clocks == 0) *slot() = profile(2);
    if (input[4] == 7 && clocks == 1) *slot() = profile(1);
    exception->ContextRecord->Eax = input[5 + clocks * 2];
    exception->ContextRecord->Edx = input[6 + clocks * 2];
    exception->ContextRecord->Eip = address + 2;
    ++clocks;
    return EXCEPTION_CONTINUE_EXECUTION;
}
static void patch(Word site, const BYTE* bytes, size_t size, BYTE* old) {
    BYTE* at = reinterpret_cast<BYTE*>(image + site);
    DWORD protection, ignored;
    CHECK(VirtualProtect(at, size, PAGE_EXECUTE_READWRITE, &protection));
    if (old) std::memcpy(old, at, size);
    std::memcpy(at, bytes, size);
    CHECK(FlushInstructionCache(GetCurrentProcess(), at, size));
    CHECK(VirtualProtect(at, size, protection, &ignored));
}
static void hook_call(Word site, Word target, BYTE (&old)[5]) {
    const BYTE* at = reinterpret_cast<const BYTE*>(image + site);
    CHECK(at[0] == 0xe8);
    Word displacement;
    std::memcpy(&displacement, at + 1, 4);
    CHECK(image + site + 5 + displacement == image + (site == 0x1fa8d ? 0x2d360 : 0x2ced0));
    BYTE call[5] = {0xe8, 0, 0, 0, 0};
    displacement = target - (image + site + 5);
    std::memcpy(call + 1, &displacement, 4);
    patch(site, call, 5, old);
}
// Seed the caller stack word that becomes the original function's QI output.
__declspec(naked) static Word invoke_update(Word, Word, Word, Word) {
    __asm {
        mov eax, [esp + 4]
        mov ecx, [esp + 8]
        mov edx, [esp + 12]
        push edx
        push ecx
        mov ecx, [esp + 24]
        mov [esp - 24], ecx
        call eax
        ret
    }
}
static void run() {
    CHECK(input[0] <= 1 && input[1] <= 1 && input[3] <= 2 && input[4] <= 8 && input[9] <= 1);
    events = {}; event_count = clocks = table_choice = 0;
    building[0] = ptr(query_table.data());
    query_table[0] = ptr(reinterpret_cast<const void*>(query));
    object[0] = ptr(table_a.data());
    for (auto* table : {&table_a, &table_b})
        (*table)[0x30 / 4] = ptr(reinterpret_cast<const void*>(identity));
    table_a[0x2c / 4] = ptr(reinterpret_cast<const void*>(update_a));
    table_b[0x2c / 4] = ptr(reinterpret_cast<const void*>(update_b));
    profile_a = {0xfffffff0, 0xffffffff, 0xffffffff, ptr(stack_a.data())};
    profile_b = {0x12345678, 0xabcdef01, 7, ptr(stack_b.data())};
    stack_a = {}; stack_b = {};
    for (auto* stack : {&stack_a, &stack_b}) {
        (*stack)[0] = 1;
        (*stack)[1] = 0xfeedbeef;
        (*stack)[2] = 0xfffffff8;
        (*stack)[3] = 1;
        (*stack)[4] = 0x30;
        (*stack)[5] = 0;
    }
    *slot() = profile(input[3]);
    FpuState before{}, after{};
    const unsigned short control = 0x007f;
    __asm { fninit }
    __asm { fldcw control }
    __asm { fld1 }
    __asm { fnsave before }
    std::memset(before.st + 1, 0, 70);
    __asm { frstor before }
    Word eax = 0;
    if (input[0] == 0) {
        eax = invoke_update(image + 0x1fa20, 0x11223344, input[1] ? ptr(building.data()) : 0,
            input[9] == 1 ? ptr(object.data()) : 0);
    } else {
        using Unwind = void (__fastcall*)(Word*);
        Word address = ptr(slot());
        reinterpret_cast<Unwind>(image + 0x2020)(&address);
    }
    __asm { fnsave after }
    CHECK((before.cw & 0xffff) == (after.cw & 0xffff));
    CHECK((before.sw & 0xffff) == (after.sw & 0xffff));
    CHECK((before.tw & 0xffff) == (after.tw & 0xffff));
    CHECK(std::memcmp(before.st, after.st, sizeof(before.st)) == 0);
    Reply reply{};
    size_t index = 0;
    reply[index++] = eax; reply[index++] = profile_token(*slot()); reply[index++] = event_count;
    for (const auto& e : events) for (Word value : e) reply[index++] = value;
    reply[index++] = table_choice;
    for (auto p : {profile_a, profile_b}) {
        p[3] = p[3] == ptr(stack_a.data()) ? StackA : StackB;
        for (Word value : p) reply[index++] = value;
    }
    for (auto s : {stack_a, stack_b}) for (Word value : s) reply[index++] = value;
    CHECK(index == reply.size());
    CHECK(std::fwrite(reply.data(), 4, reply.size(), stdout) == reply.size());
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    constexpr std::array<BYTE, 32> sha = {0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,
        0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,0x1e,0x95,0x84,0xca,0x08,0x58,
        0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea};
    const HMODULE module = map_gog_image(argv[1], 294912, sha);
    if (!module) return 3;
    image = ptr(module);
    CHECK(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    const Word saved_profile = *slot();
    const auto handler = AddVectoredExceptionHandler(1, clock_trap);
    CHECK(handler);
    constexpr Word sites[] = {0x1fa51, 0x1faab, 0x1fae5, 0x2030};
    BYTE old_clock[4][2], old_open[5], old_text[5];
    const BYTE trap[] = {0xcc, 0x90};
    for (size_t i = 0; i < 4; ++i) {
        const BYTE* at = reinterpret_cast<const BYTE*>(image + sites[i]);
        CHECK(at[0] == 0x0f && at[1] == 0x31);
        patch(sites[i], trap, 2, old_clock[i]);
    }
    hook_call(0x1fa8d, ptr(reinterpret_cast<const void*>(open_log)), old_open);
    hook_call(0x1fa94, ptr(reinterpret_cast<const void*>(text_log)), old_text);
    while (true) {
        const size_t count = std::fread(input.data(), 4, input.size(), stdin);
        if (!count && std::feof(stdin)) break;
        CHECK(count == input.size());
        run();
    }
    *slot() = saved_profile;
    patch(0x1fa94, old_text, 5, nullptr);
    patch(0x1fa8d, old_open, 5, nullptr);
    for (size_t i = 0; i < 4; ++i) patch(sites[i], old_clock[i], 2, nullptr);
    CHECK(RemoveVectoredExceptionHandler(handler));
    CHECK(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
