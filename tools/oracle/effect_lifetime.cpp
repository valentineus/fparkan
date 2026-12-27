// Effect.dll 0x3bf0, 0x3bd0 and 0x3d20. Standalone x86 fixture.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\effect_lifetime.cpp /Fo:target\oracle\effect_lifetime.obj /Fe:target\oracle\effect_lifetime.exe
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
using Manager = std::array<Word, 46>;
struct Request { Word op, flags, count, slots[3], allocations, mutation; };
struct Event { Word kind, address, argument; Manager manager; };
struct Response { Word eax, count; Manager manager; std::array<Event, 9> events; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 32 && sizeof(Response) == 1956);

static Request input;
static Response output;
static Manager manager;
static std::array<Word, 3> slots, alternate;
static std::array<std::array<Word, 1>, 3> children;
static std::array<std::array<Word, 1>, 4> allocations;
static std::array<Word, 1> child_table;
static std::array<Word, 21> alternate_table;
static BYTE* image;
static Word child_calls;
static constexpr Word ManagerAddress = 0x30000, SlotsAddress = 0x40000;
static constexpr Word AlternateAddress = 0x41000, ChildAddress = 0x50000;
static constexpr Word AllocationAddress = 0x60000, ChildTableAddress = 0x70000;

static void check(bool ok) { if (!ok) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word normalize(Word value) {
    if (value == ptr(manager.data())) return ManagerAddress;
    if (value == ptr(slots.data())) return SlotsAddress;
    if (value == ptr(alternate.data())) return AlternateAddress;
    if (value == ptr(child_table.data())) return ChildTableAddress;
    if (value == ptr(alternate_table.data())) return 0x71000;
    for (Word i = 0; i < children.size(); ++i)
        if (value == ptr(children[i].data())) return ChildAddress + 0x1000 * i;
    for (Word i = 0; i < allocations.size(); ++i)
        if (value == ptr(allocations[i].data())) return AllocationAddress + 0x1000 * i;
    constexpr Word tables[] = {0x1e478, 0x1e470, 0x1e4cc, 0x1e4d0, 0x1e4e0, 0x1e4d4};
    for (Word table : tables) if (value == ptr(image + table)) return 0x10000000 + table;
    return value;
}
static Manager snapshot() {
    Manager result = manager;
    for (Word& value : result) value = normalize(value);
    return result;
}
static void event(Word kind, Word address, Word argument) {
    check(output.count < output.events.size());
    output.events[output.count++] = {kind, normalize(address), argument, snapshot()};
}
static Word __fastcall child_delete(Word* child, void*, Word flags) {
    event(1, ptr(child), flags);
    if (++child_calls == 1) {
        if (input.mutation == 1) manager[0x4c / 4] = 0;
        if (input.mutation == 2) manager[0x4c / 4] = 3;
        if (input.mutation == 3) manager[0x48 / 4] = ptr(alternate.data());
    }
    return 0;
}
static void __cdecl free_hook(void* address) {
    event(2, ptr(address), 0);
    if (input.mutation == 4 && address == allocations[3].data()) manager[0x78 / 4] = 0;
}
static Word __fastcall custom_delete(Word* receiver, void*, Word flags) {
    event(3, ptr(receiver), flags);
    return ptr(receiver);
}

static void set_manager_slot(Word value) {
    BYTE* slot = image + 0x1e4c8;
    DWORD old{}, ignored{};
    check(VirtualProtect(slot, 4, PAGE_READWRITE, &old) != 0);
    std::memcpy(slot, &value, 4);
    check(VirtualProtect(slot, 4, old, &ignored) != 0);
}
static void hook_delete() {
    BYTE* target = image + 0x14849;
    DWORD old{}, ignored{};
    check(VirtualProtect(target, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    target[0] = 0xe9;
    const Word displacement = ptr(reinterpret_cast<const void*>(&free_hook)) - ptr(target + 5);
    std::memcpy(target + 1, &displacement, sizeof(displacement));
    check(FlushInstructionCache(GetCurrentProcess(), target, 5) != 0);
    check(VirtualProtect(target, 5, old, &ignored) != 0);
}
static Word child_pointer(Word id) { return id ? ptr(children[id - 1].data()) : 0; }
static bool run() {
    if (input.op > 3 || input.count > 3 || input.allocations > 31 || input.mutation > 6 ||
        (input.count && !(input.allocations & 1))) return false;
    for (Word id : input.slots) if (id > 3) return false;
    output = {}; child_calls = 0;
    for (Word i = 0; i < manager.size(); ++i) manager[i] = 0xabcd0000 + i * 0x101;
    manager[0] = ptr(image + 0x1e478); manager[1] = ptr(image + 0x1e470);
    if (input.op == 2 && input.mutation == 6) {
        alternate_table.fill(0);
        alternate_table[20] = ptr(image + 0x3bd0);
        manager[0] = ptr(alternate_table.data());
    }
    child_table[0] = ptr(reinterpret_cast<const void*>(&child_delete));
    for (Word i = 0; i < children.size(); ++i) children[i][0] = ptr(child_table.data());
    for (Word i = 0; i < slots.size(); ++i) {
        slots[i] = child_pointer(input.slots[i]);
        alternate[i] = child_pointer(3 - i);
    }
    manager[0x48 / 4] = input.allocations & 1 ? ptr(slots.data()) : 0;
    manager[0x4c / 4] = input.count;
    for (Word i = 0; i < allocations.size(); ++i)
        manager[(0x58 + i * 0x10) / 4] = input.allocations & (2u << i) ? ptr(allocations[i].data()) : 0;
    using Destroy = void(__fastcall*)(Word*, void*);
    using Delete = Word(__thiscall*)(Word*, Word);
    using Release = Word(__fastcall*)(Word*, void*);
    if (input.op == 0) reinterpret_cast<Destroy>(image + 0x3bf0)(manager.data(), nullptr);
    if (input.op == 1) output.eax = normalize(reinterpret_cast<Delete>(image + 0x3bd0)(manager.data(), input.flags));
    if (input.op == 2) {
        if (input.mutation == 5) set_manager_slot(ptr(reinterpret_cast<const void*>(&custom_delete)));
        output.eax = reinterpret_cast<Release>(image + 0x3d20)(manager.data(), nullptr);
        if (input.mutation == 5) set_manager_slot(ptr(image + 0x3bd0));
    }
    if (input.op == 3) output.eax = reinterpret_cast<Release>(image + 0x3d20)(nullptr, nullptr);
    output.manager = snapshot();
    return true;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0x38,0x6a,0x3e,0x8d,0xb1,0xce,0x23,0xf6,0x19,0x57,0x82,0x5d,0x63,0x3c,0x7d,0xae,
        0x1e,0xd4,0x0c,0x25,0xca,0xb0,0xcf,0x10,0xa5,0x34,0x38,0x5f,0xd7,0xce,0xe7,0x89};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 163840, sha));
    if (!image) return 2;
    hook_delete();
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    if (std::fflush(stdout)) return 6;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
