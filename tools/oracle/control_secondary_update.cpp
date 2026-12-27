// Control.dll 0x20900. The three external calls are intercepted in the mapped
// image. The original file is never modified. Nested 0x20d90/0x20ea0 run in DLL.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr Word MEM = 0x2800, DEVICE = 0x100, DESC0 = 0x300, DESC1 = 0x380;
constexpr Word OWNER = 0x500, BINDINGS = 0x1000, HEADER = 0x1800;
constexpr Word ROW_TABLE = 0x1900, PROFILE = 0x1c00, KEYS = 0x2000, ROWS = 0x2400;
constexpr Word MAX_EVENTS = 8;
static_assert(sizeof(void*) == 4);

struct FpuImage {
    Word control, status, tags, pointers[4];
    std::array<BYTE, 80> registers;
};
struct Event {
    Word kind, arg0, arg1, status, tags;
    std::array<BYTE, 80> registers;
};
struct Input {
    Word gate, mutation, argument, status, tags;
    std::array<BYTE, 80> registers;
    std::array<BYTE, MEM> memory;
};
struct Result {
    Word status, tags, event_count;
    std::array<BYTE, 80> registers;
    std::array<Event, MAX_EVENTS> events;
    std::array<BYTE, MEM> memory;
};
static_assert(sizeof(FpuImage) == 108 && sizeof(Event) == 100);
static_assert(sizeof(Input) == 100 + MEM && sizeof(Result) == 892 + MEM);

static Word get(const BYTE* p, Word offset) {
    Word value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
static void put(BYTE* p, Word offset, Word value) {
    std::memcpy(p + offset, &value, sizeof(value));
}
static Word address(const BYTE* p) { return reinterpret_cast<Word>(p); }

struct Session {
    const Input* input;
    Result* result;
    BYTE* memory;
    BYTE* dll;
    bool failed;
};
static Session* current;

static void event(Word kind, Word arg0, Word arg1) {
    FpuImage image{};
    __asm {
        fnsave image
        frstor image
    }
    if (current->result->event_count >= MAX_EVENTS) {
        current->failed = true;
        return;
    }
    auto& out = current->result->events[current->result->event_count++];
    out = {kind, arg0, arg1, image.status & 0xffff, image.tags & 0xffff, image.registers};
    BYTE* m = current->memory;
    const Word mutation = current->input->mutation;
    if (kind == 1 && mutation == 1) {
        put(m, DEVICE + 0x48, address(m + DESC1));
        put(m, DEVICE + 0x50, 0);
        m[DEVICE + 0x99] = 0x5a;
    } else if (kind == 2 && (mutation == 2 || mutation == 3)) {
        put(m, DEVICE + 0x48, address(m + DESC1));
        put(m, DEVICE + 0x20, mutation == 2 ? 0 : 3);
        m[DEVICE + 0x99] = 0xa5;
    } else if (kind == 3 && arg0 == 0 && (mutation == 4 || mutation == 5)) {
        put(m, DEVICE + 0x20, mutation == 4 ? 1 : 4);
        put(m, DEVICE + 0x48, address(m + DESC1));
        put(m, DEVICE + 0x94, mutation == 4 ? 0xbf00'0000 : 0x3f40'0000);
    } else if (kind == 1 && mutation == 6) {
        put(m, DEVICE + 0x48, address(m + DESC1));
        put(m, DEVICE + 0x20, 3);
        put(m, DEVICE + 0x50, 9);
        m[DEVICE + 0x99] = 0;
    }
}

static Word __fastcall virtual_8(void* device, void*) {
    if (device != current->memory + DEVICE) current->failed = true;
    event(1, 0, 0);
    return current->input->gate;
}
static void __fastcall effect_221e0(void* device, void*, Word group) {
    if (device != current->memory + DEVICE) current->failed = true;
    event(2, group, 0);
}
static void __fastcall extend_22120(void* device, void*, Word row, Word multiplier) {
    if (device != current->memory + DEVICE) current->failed = true;
    event(3, row, multiplier);
    if (current->input->argument & 0x8000'0000) {
        void* entry = current->dll + 0x22120;
        __asm {
            push multiplier
            push row
            mov ecx, device
            call entry
        }
    }
}

static bool patch_call(BYTE* dll, Word site_rva, Word original_rva, const void* replacement) {
    BYTE* site = dll + site_rva;
    if (site[0] != 0xe8) return false;
    const Word target = address(site + 5) + get(site, 1);
    if (target != address(dll + original_rva)) return false;
    DWORD previous, ignored;
    if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &previous)) return false;
    put(site, 1, address(static_cast<const BYTE*>(replacement)) - address(site + 5));
    const bool restored = VirtualProtect(site, 5, previous, &ignored) != 0;
    return FlushInstructionCache(GetCurrentProcess(), site, 5) && restored;
}

static constexpr Word POINTERS[] = {
    DEVICE + 0x1c, DEVICE + 0x28, DEVICE + 0x3c, DEVICE + 0x48,
    OWNER + 0x46c, OWNER + 0xc4, HEADER + 4,
    ROW_TABLE, ROW_TABLE + 20, ROW_TABLE + 40, ROW_TABLE + 60,
};

static bool valid(const Input& in) {
    const BYTE* m = in.memory.data();
    const Word bindings = get(m, DEVICE + 0x1c);
    const bool alias = bindings == DEVICE + 4;
    if (get(m, DEVICE) != 0 || (bindings != BINDINGS && !alias) ||
        (alias && (get(m, DEVICE + 0x20) > 1 || get(m, DEVICE + 4) >= 4 || in.mutation != 0)) ||
        get(m, DEVICE + 0x28) != HEADER || get(m, DEVICE + 0x3c) != OWNER ||
        (get(m, DEVICE + 0x48) != DESC0 && get(m, DEVICE + 0x48) != DESC1) ||
        get(m, DEVICE + 0x20) > 4 || get(m, OWNER + 0x38c) > 4 ||
        get(m, OWNER + 0x46c) != PROFILE || get(m, OWNER + 0xc4) != KEYS ||
        get(m, HEADER + 4) != ROW_TABLE || in.mutation > 6) return false;
    for (Word i = 0; i < 4; ++i) {
        if (get(m, BINDINGS + 20 * i) >= 4 || get(m, ROW_TABLE + 20 * i) != ROWS + 0x40 * i)
            return false;
    }
    return true;
}

static bool run(BYTE* dll, const Input& in, Result& out, void** vtable) {
    if (!valid(in)) return false;
    alignas(16) auto memory = in.memory;
    BYTE* m = memory.data();
    for (const Word slot : POINTERS) put(m, slot, address(m) + get(m, slot));
    put(m, DEVICE, reinterpret_cast<Word>(vtable));
    Session session{&in, &out, m, dll, false};
    current = &session;
    FpuImage before{0x007f, in.status, in.tags, {}, in.registers}, after{};
    alignas(16) BYTE saved[512];
    void* receiver = m + DEVICE;
    void* entry = dll + 0x20900;
    const Word argument = in.argument;
    __asm {
        fxsave saved
        frstor before
        mov ecx, receiver
        push argument
        call entry
        fnsave after
        fxrstor saved
    }
    current = nullptr;
    out.status = after.status & 0xffff;
    out.tags = after.tags & 0xffff;
    out.registers = after.registers;
    put(m, DEVICE, 0);
    for (const Word slot : POINTERS) put(m, slot, get(m, slot) - address(m));
    out.memory = memory;
    return !session.failed;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 1;
    auto module = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
        0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
    if (!module) return 2;
    BYTE* dll = reinterpret_cast<BYTE*>(module);
    if (!patch_call(dll, 0x20931, 0x221e0, reinterpret_cast<const void*>(&effect_221e0)) ||
        !patch_call(dll, 0x2095a, 0x221e0, reinterpret_cast<const void*>(&effect_221e0)) ||
        !patch_call(dll, 0x20d40, 0x22120, reinterpret_cast<const void*>(&extend_22120))) return 3;
    void* vtable[3] = {nullptr, nullptr, reinterpret_cast<void*>(&virtual_8)};
    for (;;) {
        Input input;
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes && std::feof(stdin)) break;
        Result result{};
        if (bytes != sizeof(input) || !run(dll, input, result, vtable) ||
            std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 4;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 5;
}
