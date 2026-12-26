#pragma once

#include "gog_camera.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");

static Word read(const void* p, unsigned offset) {
    Word value;
    std::memcpy(&value, static_cast<const BYTE*>(p) + offset, 4);
    return value;
}
static void write(void* p, unsigned offset, Word value) {
    std::memcpy(static_cast<BYTE*>(p) + offset, &value, 4);
}
static void pointer(void* p, unsigned offset, const void* value) {
    write(p, offset, reinterpret_cast<Word>(value));
}
static uint16_t status_word() {
    uint16_t status;
    __asm fnstsw status
    return status;
}

struct Event {
    Word kind, argument, time, offset[3];
    uint16_t status;
    Word matrix[16];
};
struct Record {
    const char* name;
    Word clock;
    BYTE before[0x38], after[0x38]; // Device +0xa0 through +0xd7.
    uint16_t before_status, status;
    unsigned count;
    Event events[8];
};
struct Object { Word* table; };
// The native matrix kernels require the fixture's 16-byte alignment.
#pragma warning(push)
#pragma warning(disable: 4324)
struct Fixture {
    alignas(16) BYTE device[0xdc], owner[0x548];
    alignas(16) BYTE descriptor[8], authored[2][20], cpt[4][12], types[4][0x24];
    alignas(16) Word matrices[2][16];
    Word index;
    Word receiver_table[8], flag_table[0x54 / 4], mesh_table[5];
    Object receiver, flags, mesh;
    Word flag_bits;
};
#pragma warning(pop)
static Fixture fixture;
static Record* current;
static bool valid;

// All callbacks use integer operations. Capture the x87 status before doing
// any other work, and keep pointer values out of the recorded evidence.
static Event* event(Word kind, Word argument) {
    const uint16_t status = status_word();
    if (!current || current->count == 8) { valid = false; return nullptr; }
    Event* e = &current->events[current->count++];
    e->kind = kind;
    e->argument = argument;
    e->time = read(fixture.device, 0xa0);
    for (unsigned i = 0; i < 3; ++i) e->offset[i] = read(fixture.device, 0xbc + i * 4);
    e->status = status;
    return e;
}
static void __fastcall get_flags(Object* self, Word mode, Object** out) {
    if (self != &fixture.receiver || mode != 8 || !out) { valid = false; return; }
    event(1, mode);
    *out = &fixture.flags;
}
static Word __stdcall enabled(Object* self) {
    if (self != &fixture.flags) valid = false;
    event(2, fixture.flag_bits);
    return fixture.flag_bits;
}
static void __stdcall get_mesh(Object* self, Word node, Word zero, const Word** out) {
    if (self != &fixture.mesh || zero || !out) { valid = false; return; }
    event(3, node);
    const Word first = read(fixture.cpt[2], 8), second = read(fixture.cpt[3], 8);
    if (node == first) *out = fixture.matrices[0];
    else if (node == second) *out = fixture.matrices[1];
    else { *out = nullptr; valid = false; }
}
static void __stdcall submit(Object* self, Word zero, const Word* matrix) {
    if (self != &fixture.receiver || zero || !matrix) { valid = false; return; }
    Event* e = event(4, 0);
    if (e) for (unsigned i = 0; i < 16; ++i) e->matrix[i] = matrix[i];
}

static void setup_fixture(Word node_a, Word node_b) {
    std::memset(&fixture, 0, sizeof(fixture));
    fixture.receiver.table = fixture.receiver_table;
    fixture.flags.table = fixture.flag_table;
    fixture.mesh.table = fixture.mesh_table;
    fixture.receiver_table[0] = reinterpret_cast<Word>(&get_flags);
    fixture.receiver_table[0x1c / 4] = reinterpret_cast<Word>(&submit);
    fixture.flag_table[0x50 / 4] = reinterpret_cast<Word>(&enabled);
    fixture.mesh_table[0x10 / 4] = reinterpret_cast<Word>(&get_mesh);
    fixture.flag_bits = 1;
    fixture.index = 1;
    pointer(fixture.device, 0x1c, &fixture.index);
    pointer(fixture.device, 0x28, fixture.descriptor);
    pointer(fixture.device, 0x38, &fixture.receiver);
    pointer(fixture.device, 0x3c, fixture.owner);
    pointer(fixture.descriptor, 4, fixture.authored);
    pointer(fixture.owner, 0x20, &fixture.mesh);
    pointer(fixture.owner, 0x58, fixture.cpt);
    write(fixture.authored[0], 8, 0);
    write(fixture.authored[0], 12, 1);
    write(fixture.authored[1], 8, 2);
    write(fixture.authored[1], 12, 3);
    for (unsigned i = 0; i < 4; ++i) {
        pointer(fixture.cpt[i], 0, fixture.types[i]);
        write(fixture.cpt[i], 8, i < 2 ? 700 + i : i == 2 ? node_a : node_b);
    }
}
