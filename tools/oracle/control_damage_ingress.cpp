// SHA-checked x86 Control.dll +0xebc0. The shield calculation remains native.
// The three direct recipient calls (+0x10030/+0x11130/+0x11220) are
// intercepted at entry so this fixture observes the ingress boundary.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Fpu = std::array<BYTE, 108>;
using Owner = std::array<Word, 0x5b4 / 4>;
using Record = std::array<Word, 18>;
using Rows = std::array<Word, 4 * 0x2c / 4>;
struct Request { Owner owner; Record source; Rows rows; Word config[32]; Fpu fp; };
struct Event { Word kind, receiver, argument, extra, record_class; Record record; };
struct Response {
    Owner owner; Record source, local; Rows rows; Word copies, count;
    std::array<Event, 48> events; Fpu fp;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 0x5b4 + 0x48 + 4 * 0x2c + 32 * 4 + 108);
static_assert(sizeof(Event) == 23 * 4);
static_assert(sizeof(Response) == 0x5b4 + 2 * 0x48 + 4 * 0x2c + 8 + 48 * 23 * 4 + 108);

static Request input;
static Response output;
static Owner owner;
static Record source;
static Rows rows;
static Word scene[1], shield[1], target[1], kind, owner_table[26], scene_table[14];
static Word shield_table[16], target_table[15], *active_local;
static bool mutated;
static BYTE* image;
static constexpr Word Scene = 1, Shield = 2, Row = 3, Type = 4, Target = 7;
static void check(bool ok) { if (!ok) std::abort(); }
static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word pointer(Word id) {
    switch (id) {
        case 0: return 0;
        case Scene: return address(scene);
        case Shield: return address(shield);
        case Row: return address(rows.data());
        case Type: return address(&kind);
        case Target: return address(target);
        default: std::abort();
    }
}
static Word identity(Word p) {
    if (!p) return 0;
    for (Word id : {Scene, Shield, Row, Type, Target}) if (p == pointer(id)) return id;
    if (p == address(owner.data())) return 6;
    std::abort();
}
static Record normalized(const Word* p) {
    Record result;
    std::memcpy(result.data(), p, 0x48);
    check(result[0] == pointer(Type));
    result[0] = Type;
    return result;
}
static void sync_local() {
    if (active_local) output.local = normalized(active_local);
}
// Config 20..22 select a single callback, mutation kind and value.
static void mutate(Word event) {
    if (mutated || input.config[20] != event) return;
    mutated = true;
    const Word value = input.config[22];
    switch (input.config[21]) {
        case 0: break;
        case 1: check(value <= 4); owner[0x560 / 4] = value; break;
        case 2: {
            Word index = input.config[23]; check(index < 4);
            reinterpret_cast<BYTE*>(rows.data())[index * 0x2c + 0x28] = static_cast<BYTE>(value);
            break;
        }
        case 3: source[0x18 / 4] = value; break;
        case 4: if (active_local) active_local[0x34 / 4] = value; break;
        default: std::abort();
    }
}
static void event(Word id, Word receiver, Word arg = 0, Word extra = 0, Word* record = nullptr) {
    check(output.count < output.events.size());
    Event& e = output.events[output.count++];
    e.kind = id; e.receiver = receiver; e.argument = arg; e.extra = extra;
    if (record) {
        e.record_class = record == source.data() ? 1 : 2;
        e.record = normalized(record);
    }
    mutate(id);
    sync_local();
}
static void __stdcall scene_notify(Word* self, Word a, Word b, Word source_id) {
    check(self == scene && a == 0x10 && b == 0x19);
    event(1, Scene, source_id, b);
}
static Word __fastcall scene_id(Word* self, Word) {
    check(self == scene);
    event(7, Scene);
    return input.config[1];
}
static Word __fastcall reverse_count(Word* self, Word) {
    check(self == shield); event(2, Shield); return input.config[2];
}
static Word __fastcall reverse_kind(Word* self, Word index) {
    check(self == shield && index < 4); event(3, Shield, index); return input.config[3 + index];
}
static BYTE __fastcall reverse_query(Word* self, Word index, Word selector, Word* value) {
    check(self == shield && index < 4 && selector == 0x200);
    event(4, Shield, index, *value);
    if (input.config[25] & (1u << index)) *value = input.config[7 + index];
    return static_cast<BYTE>((input.config[11] >> index) & 1);
}
static Word __fastcall query_owner(Word* self, Word iid, Word* value) {
    check(self == owner.data() && iid == 0x17 && *value == 0);
    event(5, 6, iid);
    if (input.config[12]) *value = pointer(Target);
    return input.config[12];
}
static void __stdcall reverse_commit(Word* self, Word index) {
    check(self == target); event(6, Target, index);
}
static void __fastcall position(Word* self, Word selector, Word* out) {
    check(self == shield && selector == 2);
    event(8, Shield, selector);
    std::memcpy(out, input.config + 15, 16);
}
static Word __fastcall sector(Word* self, Word selector) {
    check(self == shield && selector == 0); event(9, Shield, selector); return input.config[14];
}
static const Word* __fastcall capacity_event(Word* self, Word sector_id) {
    check(self == shield); event(10, Shield, sector_id); return input.config + 13;
}
static __declspec(naked) void __fastcall capacity() {
    __asm {
        call capacity_event
        fld dword ptr [eax]
        ret
    }
}
static void __fastcall adjust(Word* self, Word sector_id, Word unused) {
    check(self == shield); event(11, Shield, sector_id, unused);
}
static void __fastcall prepare(Word* self, Word, Word index, Word* record) {
    check(self == owner.data()); event(12, 6, index, 0, record);
}
static void __fastcall dispatch(Word* self, Word, Word index, Word* record) {
    check(self == owner.data()); event(13, 6, index, 0, record);
}
static void __fastcall enable(Word* self, Word, Word index, Word flag) {
    check(self == owner.data()); event(14, 6, index, flag);
}
static void __fastcall reset(Word* self, Word, Word index, Word flag) {
    check(self == owner.data()); event(15, 6, index, flag);
}
static void __fastcall absorb(Word* self, Word edx, Word* record) {
    check(self == owner.data() && !active_local);
    active_local = record;
    ++output.copies;
    using Function = void (__fastcall *)(Word*, Word, Word*);
    reinterpret_cast<Function>(image + 0xff00)(self, edx, record);
    sync_local();
}
static void patch_call(Word rva) {
    BYTE* p = image + rva;
    int32_t old;
    std::memcpy(&old, p + 1, 4);
    check(p[0] == 0xe8 && p + 5 + old == image + 0xff00);
    DWORD prot; check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &prot) != 0);
    const int32_t rel = reinterpret_cast<BYTE*>(&absorb) - (p + 5);
    std::memcpy(p + 1, &rel, 4);
    DWORD ignored; check(VirtualProtect(p, 5, prot, &ignored) != 0);
    FlushInstructionCache(GetCurrentProcess(), p, 5);
}
static void patch_entry(Word rva, const void* function) {
    BYTE* p = image + rva;
    DWORD prot; check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &prot) != 0);
    p[0] = 0xe9;
    const int32_t rel = static_cast<const BYTE*>(function) - (p + 5);
    std::memcpy(p + 1, &rel, 4);
    DWORD ignored; check(VirtualProtect(p, 5, prot, &ignored) != 0);
    FlushInstructionCache(GetCurrentProcess(), p, 5);
}
static void invoke(Fpu& final) {
    alignas(16) BYTE saved[512];
    const BYTE* start = input.fp.data();
    BYTE* end = final.data();
    Word* receiver = owner.data() + 1;
    Word* arg = source.data();
    BYTE* entry = image + 0xebc0;
    const Word scratch = input.config[24];
    __asm {
        fxsave saved
        mov eax, start
        frstor [eax]
        push arg
        push receiver
        mov eax, scratch
        mov dword ptr [esp - 98h], eax
        call entry
        mov eax, end
        fnsave [eax]
        fxrstor saved
    }
}
static bool run() {
    uint16_t cw; std::memcpy(&cw, input.fp.data(), 2);
    const bool valid_index = input.source[3] != 0 && input.source[4] != 0xfffffffe &&
                             input.source[5] != 0xffffffff;
    if (cw != 0x007f || input.owner[0x1c / 4] != Scene ||
        (input.owner[0x38 / 4] != 0 && input.owner[0x38 / 4] != Shield) ||
        input.owner[0x55c / 4] != Row || input.owner[0x560 / 4] > 4 ||
        input.source[0] != Type || input.config[2] > 4 ||
        (input.config[0] == 2 && valid_index && input.source[4] >= 4) ||
        input.config[20] > 15 || input.config[21] > 4 ||
        (input.config[21] == 1 && input.config[22] > 4) ||
        (input.config[21] == 2 && input.config[23] >= 4))
        return false;
    owner = input.owner; source = input.source; rows = input.rows;
    owner[0] = address(owner_table);
    owner[0x1c / 4] = pointer(Scene);
    owner[0x38 / 4] = pointer(input.owner[0x38 / 4]);
    owner[0x55c / 4] = pointer(Row);
    source[0] = pointer(Type); kind = input.config[0];
    output = {}; active_local = nullptr; mutated = false;
    Fpu final{}; invoke(final);
    output.owner = owner;
    output.owner[0] = input.owner[0];
    output.owner[0x1c / 4] = identity(owner[0x1c / 4]);
    output.owner[0x38 / 4] = identity(owner[0x38 / 4]);
    output.owner[0x55c / 4] = identity(owner[0x55c / 4]);
    output.source = normalized(source.data());
    output.rows = rows;
    std::memcpy(output.fp.data(), final.data(), 2);
    std::memcpy(output.fp.data() + 4, final.data() + 4, 2);
    std::memcpy(output.fp.data() + 8, final.data() + 8, 2);
    std::memcpy(output.fp.data() + 28, final.data() + 28, 80);
    return true;
}
int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 299008, sha));
    if (!image) return 2;
    owner_table[0] = address(reinterpret_cast<void*>(&query_owner));
    owner_table[0x64 / 4] = address(reinterpret_cast<void*>(&dispatch));
    scene_table[0x24 / 4] = address(reinterpret_cast<void*>(&scene_id));
    scene_table[0x34 / 4] = address(reinterpret_cast<void*>(&scene_notify));
    shield_table[0x0c / 4] = address(reinterpret_cast<void*>(&reverse_count));
    shield_table[0x18 / 4] = address(reinterpret_cast<void*>(&reverse_query));
    shield_table[0x20 / 4] = address(reinterpret_cast<void*>(&reverse_kind));
    shield_table[0x30 / 4] = address(reinterpret_cast<void*>(&position));
    shield_table[0x34 / 4] = address(reinterpret_cast<void*>(&sector));
    shield_table[0x38 / 4] = address(reinterpret_cast<void*>(&capacity));
    shield_table[0x3c / 4] = address(reinterpret_cast<void*>(&adjust));
    target_table[0x38 / 4] = address(reinterpret_cast<void*>(&reverse_commit));
    scene[0] = address(scene_table); shield[0] = address(shield_table); target[0] = address(target_table);
    patch_call(0xed26); patch_call(0xef3c);
    patch_entry(0x10030, reinterpret_cast<const void*>(&prepare));
    patch_entry(0x11130, reinterpret_cast<const void*>(&enable));
    patch_entry(0x11220, reinterpret_cast<const void*>(&reset));
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 3;
    for (;;) {
        const size_t n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n) return std::ferror(stdin) ? 4 : 0;
        if (n != sizeof(input) || !run()) return 4;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
