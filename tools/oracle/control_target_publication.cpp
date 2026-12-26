// Control.dll target publication at 2edf0, 2cb00, 280d0, 28130 and 2a160.
// Build for x86 with /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Binary stdin/stdout contain the packets in target_publication/tests.rs.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
constexpr size_t request_words = 76, events_max = 12, event_words = 22;
constexpr size_t request_bytes = request_words * 4 + 108;
constexpr size_t stack_out = (44 + events_max * event_words) * 4;
constexpr size_t response_bytes = stack_out + 96;
constexpr Word override_eax = 0xfedcba98;
using Send = Word (__stdcall*)(void*, Word, Word, Word);
using OwnerCall = Word (__fastcall*)(void*, const Word*);
using Set = Word (__thiscall*)(void*, const Word*);
using Publish = Word (__fastcall*)(void*);
using Sample = Word (__thiscall*)(void*);

template<size_t N> using Words = std::array<Word, N>;
constexpr size_t at(unsigned offset) { return offset / 4; }

struct Fixture {
    const Word* in;
    Words<13> outer{};
    Words<0x5d0 / 4> owner{};
    Words<0x0f4 / 4> turret{};
    std::array<Words<0x0a0 / 4>, 2> secondary{};
    std::array<Words<0x180 / 4>, 3> children{};
    Words<3> child_ptrs{};
    Words<10> rows{}, bindings{};
    Words<2> table{};
    Words<17> override_table{};
    std::array<Words<5>, 3> child_tables{};
    std::array<Words<event_words>, events_max> events{};
    Words<2> command{}, results{};
    Word event_count = 0, secondary_id, turret_present;
    bool invalid = false;

    Word* turret_ptr() { return turret.data(); }
    Word* secondary_ptr(Word id) { return id ? secondary[id - 1].data() : nullptr; }
    static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }

    void links() {
        owner[at(0x5bc)] = turret_present ? ptr(turret_ptr()) : 0;
        owner[at(0x5cc)] = ptr(secondary_ptr(secondary_id));
    }
    void mutate() {
        const Word mask = in[24];
        if (mask & 1) { turret[at(0x94)] = in[25]; turret[at(0x98)] = in[26]; }
        if (mask & 2) turret[at(0x50)] = in[27];
        if (mask & 4) turret[at(0xcc)] = in[28];
        if (mask & 8) { bindings[2] = in[29]; bindings[5 + 3] = in[30]; }
        if (mask & 16) command = {in[31], in[32]};
        if (mask & 32) secondary_id = in[33];
        if (mask & 64) turret_present = in[34];
        if (mask & 128) { secondary[0][at(0x98)] = in[35]; secondary[0][at(0x9c)] = in[36]; }
        links();
    }
    Fixture(const Word* input, BYTE* dll, Word selector, Word override_call) : in(input) {
        outer.fill(0x31a2b3c4); owner.fill(0x42b3c4d5); turret.fill(0x53c4d5e6);
        rows.fill(0x64d5e6f7); bindings.fill(0x75e6f708); table.fill(0x86170819);
        for (Word i = 0; i < 2; ++i) secondary[i].fill(0x9728192a + i);
        for (Word i = 0; i < 3; ++i) children[i].fill(0xa8392a3b + i);
        turret_present = in[3]; secondary_id = in[4]; command = {in[16], in[17]};
        outer[0] = ptr(dll + 0x3d1fc); outer[at(0x30)] = ptr(owner.data());
        owner[0] = ptr(dll + 0x3d1b4);
        if (in[5]) { override_table[at(0x40)] = override_call; owner[0] = ptr(override_table.data()); }
        links();
        turret[at(0x2c)] = 0xa5291c00 | (in[9] & 0xff);
        turret[at(0x34)] = in[8]; turret[at(0x50)] = in[7];
        turret[at(0x94)] = in[12]; turret[at(0x98)] = in[13];
        turret[at(0xb0)] = in[14]; turret[at(0xb4)] = in[15];
        turret[at(0xec)] = in[10]; turret[at(0xf0)] = in[11];
        turret[at(0x1c)] = ptr(rows.data()); turret[at(0x28)] = ptr(table.data());
        turret[at(0xc8)] = ptr(child_ptrs.data()); turret[at(0xcc)] = in[6];
        rows[0] = 0; rows[5] = 1; table[1] = ptr(bindings.data());
        bindings[2] = in[22]; bindings[5 + 3] = in[23];
        for (Word i = 0; i < 2; ++i) {
            secondary[i][at(0x98)] = in[18 + 2*i]; secondary[i][at(0x9c)] = in[19 + 2*i];
        }
        constexpr unsigned fields[] = {0x108,0x10c,0x110,0x114,0x11c,0x170,0x17c};
        for (Word i = 0; i < 3; ++i) {
            child_tables[i][at(0x10)] = selector;
            children[i][0] = ptr(child_tables[i].data());
            child_ptrs[i] = ptr(children[i].data());
            for (Word j = 0; j < 7; ++j) children[i][at(fields[j])] = in[40 + 7*i + j];
        }
    }
    const Word* source() {
        switch (in[2]) {
        case 0: return command.data();
        case 1: return &secondary[0][at(0x98)];
        case 2: return &secondary[1][at(0x98)];
        case 3: return &turret[at(0x94)];
        default: return &children[0][at(0x108)];
        }
    }
    Word selector(Word* child, Word property) {
        Word index = 0;
        while (index < 3 && child != children[index].data()) ++index;
        if (property != 9 || index == 3 || event_count >= events_max) {
            invalid = true; return 0;
        }
        const Word i = event_count++;
        auto& event = events[i];
        event = {index, i, child[at(0x108)], child[at(0x10c)], child[at(0x110)],
                 child[at(0x114)], child[at(0x11c)], child[at(0x170)], child[at(0x17c)],
                 turret[at(0x50)], turret[at(0x94)], turret[at(0x98)], turret[at(0xcc)],
                 bindings[2], bindings[5+3], secondary_id, command[0], command[1],
                 turret[at(0x34)], turret[at(0x2c)] & 0xff, turret[at(0xec)], turret[at(0xf0)]};
        if (!i) mutate();
        return in[64 + i];
    }
    Word normalize_secondary(Word value) const {
        if (!value) return 0;
        for (Word i = 0; i < 2; ++i)
            if (value == ptr(secondary[i].data())) return i + 1;
        return 0xffffffff;
    }
};

static Fixture* active;
static Word selector_result;
static Word __cdecl record_selector(Word* child, Word property) {
    const Word sample = active->selector(child, property);
    selector_result = 0xa0000000 | (active->event_count - 1);
    return sample;
}
// The native virtual method returns its sample in ST(0) and leaves an
// independent EAX. Avoid a compiler-generated floating point conversion.
static __declspec(naked) void selector_proxy() {
    __asm {
        push dword ptr [esp + 4]
        push ecx
        call record_selector
        add esp, 8
        push eax
        fld dword ptr [esp]
        add esp, 4
        mov eax, selector_result
        ret 4
    }
}

static Word __fastcall override_inner(void*, const Word*) { return override_eax; }

static bool run(const BYTE* image, const BYTE* packet, BYTE* output) {
    Words<request_words> in{};
    std::memcpy(in.data(), packet, sizeof(in));
    if (in[0] > 4 || in[1] < 1 || in[1] > 2 || in[2] > 4 || in[3] > 1 ||
        in[4] > 2 || in[5] > 1 || in[6] > 3 || in[28] > 3 || in[33] > 2 || in[34] > 1)
        return false;
    Fixture fixture(in.data(), const_cast<BYTE*>(image), reinterpret_cast<Word>(selector_proxy),
                    reinterpret_cast<Word>(override_inner));
    const auto send = reinterpret_cast<Send>(const_cast<BYTE*>(image) + 0x2edf0);
    const auto owner = reinterpret_cast<OwnerCall>(const_cast<BYTE*>(image) + 0x2cb00);
    const auto set = reinterpret_cast<Set>(const_cast<BYTE*>(image) + 0x280d0);
    const auto publish = reinterpret_cast<Publish>(const_cast<BYTE*>(image) + 0x28130);
    const auto sample = reinterpret_cast<Sample>(const_cast<BYTE*>(image) + 0x2a160);
    const auto* outer_table = reinterpret_cast<const Word*>(image + 0x3d1fc);
    const auto* inner_table = reinterpret_cast<const Word*>(image + 0x3d1b4);
    if (outer_table[at(0x34)] != reinterpret_cast<Word>(send) ||
        inner_table[at(0x40)] != reinterpret_cast<Word>(owner)) return false;

    const Fixture before = fixture;
    alignas(16) BYTE saved[512];
    Words<27> fpu{};
    std::memcpy(fpu.data(), packet + sizeof(in), 108);
    active = &fixture;
    __asm fxsave saved
    __asm frstor fpu
    for (Word i = 0; i < in[1]; ++i) {
        Word eax = 0;
        switch (in[0]) {
        case 0:
            eax = send(fixture.outer.data(), 0xabcdef01, fixture.command[0], fixture.command[1]);
            if (!in[5]) eax = fixture.normalize_secondary(eax);
            break;
        case 1:
            eax = owner(fixture.owner.data(), fixture.source());
            eax = fixture.normalize_secondary(eax); break;
        case 2: eax = set(fixture.turret.data(), fixture.source()); break;
        case 3: eax = publish(fixture.turret.data()); break;
        case 4: eax = sample(fixture.children[0].data()); break;
        default: break;
        }
        fixture.results[i] = eax;
    }
    __asm fnsave fpu
    __asm fxrstor saved
    active = nullptr;
    if (fixture.invalid || (fpu[0] & 0xffff) != 0x007f) return false;
    // Every byte outside the fields exposed by the packet must stay intact.
    auto turret_guard = before.turret;
    turret_guard[at(0x2c)] = (turret_guard[at(0x2c)] & 0xffffff00) |
                            (fixture.turret[at(0x2c)] & 0xff);
    for (unsigned field : {0x34u,0x50u,0x94u,0x98u,0xb0u,0xb4u,0xccu,0xecu,0xf0u})
        turret_guard[at(field)] = fixture.turret[at(field)];
    auto owner_guard = before.owner;
    owner_guard[at(0x5bc)] = fixture.owner[at(0x5bc)];
    owner_guard[at(0x5cc)] = fixture.owner[at(0x5cc)];
    auto binding_guard = before.bindings;
    binding_guard[2] = fixture.bindings[2]; binding_guard[8] = fixture.bindings[8];
    auto child_guard = before.children;
    auto secondary_guard = before.secondary;
    for (Word i = 0; i < 3; ++i)
        for (unsigned field : {0x108u,0x10cu,0x110u,0x114u,0x11cu,0x170u,0x17cu})
            child_guard[i][at(field)] = fixture.children[i][at(field)];
    for (Word i = 0; i < 2; ++i)
        for (unsigned field : {0x98u,0x9cu})
            secondary_guard[i][at(field)] = fixture.secondary[i][at(field)];
    if (turret_guard != fixture.turret || owner_guard != fixture.owner ||
        binding_guard != fixture.bindings || child_guard != fixture.children ||
        secondary_guard != fixture.secondary || before.outer != fixture.outer ||
        before.rows != fixture.rows || before.table != fixture.table ||
        before.child_ptrs != fixture.child_ptrs || before.child_tables != fixture.child_tables ||
        before.override_table != fixture.override_table) return false;
    std::memset(output, 0, response_bytes);
    auto put = [output](size_t index, Word value) { std::memcpy(output + index * 4, &value, 4); };
    put(0, fixture.results[0]); put(1, fixture.results[1]);
    put(2, fixture.turret_present); put(3, fixture.secondary_id);
    put(4, fixture.turret[at(0xcc)]); put(5, fixture.turret[at(0x50)]);
    put(6, fixture.turret[at(0x34)]); put(7, fixture.turret[at(0x2c)] & 0xff);
    put(8, fixture.turret[at(0xec)]); put(9, fixture.turret[at(0xf0)]);
    put(10, fixture.turret[at(0x94)]); put(11, fixture.turret[at(0x98)]);
    put(12, fixture.turret[at(0xb0)]); put(13, fixture.turret[at(0xb4)]);
    put(14, fixture.command[0]); put(15, fixture.command[1]);
    for (Word i = 0; i < 2; ++i) {
        put(16 + 2*i, fixture.secondary[i][at(0x98)]);
        put(17 + 2*i, fixture.secondary[i][at(0x9c)]);
    }
    put(20, fixture.bindings[2]); put(21, fixture.bindings[5+3]);
    constexpr unsigned fields[] = {0x108,0x10c,0x110,0x114,0x11c,0x170,0x17c};
    for (Word i = 0; i < 3; ++i)
        for (Word j = 0; j < 7; ++j) put(22 + 7*i + j, fixture.children[i][at(fields[j])]);
    put(43, fixture.event_count);
    for (Word i = 0; i < fixture.event_count; ++i)
        for (Word j = 0; j < event_words; ++j) put(44 + event_words*i + j, fixture.events[i][j]);
    const size_t base = stack_out / 4;
    put(base, fpu[0] & 0xffff); put(base+1, fpu[1] & 0xffff); put(base+2, fpu[2] & 0xffff);
    Word abridged = 0;
    for (Word i = 0; i < 8; ++i) if (((fpu[2] >> (2*i)) & 3) != 3) abridged |= 1u << i;
    put(base+3, abridged);
    std::memcpy(output + stack_out + 16, fpu.data() + 7, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto image = map_gog_image(argv[1], 299008, {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,
        0x2c,0x6e,
    });
    if (!image) return 3;
    for (;;) {
        std::array<BYTE, request_bytes> packet{};
        const size_t size = std::fread(packet.data(), 1, packet.size(), stdin);
        if (!size && std::feof(stdin)) break;
        std::array<BYTE, response_bytes> output{};
        if (size != packet.size() || !run(reinterpret_cast<BYTE*>(image), packet.data(), output.data())) {
            std::fprintf(stderr, "invalid target-publication packet or native state\n"); return 4;
        }
        if (std::fwrite(output.data(), 1, output.size(), stdout) != output.size()) return 5;
    }
    FreeLibrary(image);
    return std::fflush(stdout) == 0 ? 0 : 6;
}
