// Control.dll 0x234c0, mode 0x100. This standalone native fixture loads the
// unmodified GOG dependencies and observes the device, mesh and submit calls.
// From the project root with the x86 MSVC environment
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT tools\oracle\control_camera_motion.cpp /Fo:target\oracle\camera-motion.obj /Fe:target\oracle\camera-motion.exe
// target\oracle\camera-motion.exe "%FPARKAN_GOG_ROOT%"
#include "gog_camera.h"
#include <cstdint>
#include <cstdio>
#include <cstring>

using Word = uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");

// Exact binary32 encoding for the small integer millisecond clocks below.
constexpr Word milliseconds(Word ms) {
    if (!ms) return 0;
    unsigned exponent = 0;
    for (Word n = ms; n >>= 1;) ++exponent;
    return ((exponent + 127) << 23) | ((ms << (23 - exponent)) & 0x007fffff);
}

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
struct SetterRecord {
    unsigned before_record;
    Word clock, vector[3];
    BYTE before[0x38], after[0x38];
    uint16_t before_status, status;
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
    bool enabled;
};
#pragma warning(pop)
static Fixture fixture;
static Record records[32];
static unsigned record_count;
static SetterRecord setters[4];
static unsigned setter_count;
static const uint16_t game_control = 0x007f;
static Record* current;
static bool valid;

static void reset_fpu() {
    __asm {
        fninit
        fldcw game_control
    }
}

// RVA 0x33460 takes the exponent and base in ST(0)/ST(1).
struct PowerResult { Word value; uint16_t at_return, after_store; };
static PowerResult cubic_power(BYTE* image, Word base) {
    const Word power = 0x40400000;
    alignas(16) BYTE saved[512];
    PowerResult result{};
    void* entry = image + 0x33460;
    __asm {
        fxsave saved
        fninit
        fldcw game_control
        fld dword ptr base
        fld dword ptr power
        call entry
        fnstsw word ptr result.at_return
        fstp dword ptr result.value
        fnstsw word ptr result.after_store
        fxrstor saved
    }
    return result;
}

static void check_cubic(BYTE* image) {
    struct Vector { Word base, value; uint16_t at_return, after_store; };
    const Vector vectors[] = {
        {0x00000000, 0x00000000, 0x3820, 0x0020},
        {0x80000000, 0x80000000, 0x3820, 0x0020},
        {0x3f800000, 0x3f800000, 0x3800, 0x0000},
        {0xbf800000, 0xbf800000, 0x3820, 0x0020},
        {0x3f80624e, 0x3f8127cd, 0x3820, 0x0020},
        {0x00000001, 0x00000000, 0x3822, 0x0032},
        {0x80000001, 0x80000000, 0x3822, 0x0032},
        {0x7f7fffff, 0x7f800000, 0x3820, 0x0228},
        {0xff7fffff, 0xff800000, 0x3820, 0x0228},
    };
    for (const auto& v : vectors) {
        const PowerResult r = cubic_power(image, v.base);
        std::printf("CUBIC base=%08x value=%08x sw=%04x/%04x\n", v.base, r.value,
                    unsigned(r.at_return), unsigned(r.after_store));
        if (r.value != v.value || r.at_return != v.at_return || r.after_store != v.after_store)
            valid = false;
    }
}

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
    event(2, fixture.enabled ? 1 : 0);
    return fixture.enabled ? 1 : 0;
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

static const Word matrix0[16] = {
    0x3f800000,0,0,0x41200000, 0,0x3f800000,0,0x41a00000,
    0,0,0x3f800000,0x41f00000, 0,0,0,0x3f800000,
};
static const Word matrix1[16] = {
    0x3f800000,0,0,0xc0e00000, 0,0,0xbf800000,0x41500000,
    0,0x3f800000,0,0x40400000, 0,0,0,0x3f800000,
};

// CPT positions and directions are from Single.01's LTW-3/MTW-5 records.
// The node matrices are independent, deliberately distinguishable inputs.
static void reset(Word node_a, Word node_b, bool signed_zero, bool real_cpt) {
    std::memset(&fixture, 0, sizeof(fixture));
    std::memcpy(fixture.matrices[0], matrix0, sizeof(matrix0));
    std::memcpy(fixture.matrices[1], matrix1, sizeof(matrix1));
    fixture.receiver.table = fixture.receiver_table;
    fixture.flags.table = fixture.flag_table;
    fixture.mesh.table = fixture.mesh_table;
    fixture.receiver_table[0] = reinterpret_cast<Word>(&get_flags);
    fixture.receiver_table[0x1c / 4] = reinterpret_cast<Word>(&submit);
    fixture.flag_table[0x50 / 4] = reinterpret_cast<Word>(&enabled);
    fixture.mesh_table[0x10 / 4] = reinterpret_cast<Word>(&get_mesh);
    fixture.enabled = true;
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
    for (unsigned i = 0; i < 3; ++i) {
        write(fixture.types[2], 0x0c + i * 4, real_cpt ? (i == 0 && signed_zero ? 0x80000000 : 0) :
              (i == 0 ? 0x3f800000 : i == 1 ? 0x40000000 : 0x40400000));
        write(fixture.types[2], 0x18 + i * 4, real_cpt ? (i == 2 ? 0x3f800000 : 0) :
              (i == 0 ? 0x3e800000 : i == 1 ? 0x3f000000 : 0x3f800000));
        write(fixture.types[3], 0x0c + i * 4, real_cpt ? (i == 1 ? 0x3f000000 : 0) :
              (i == 0 ? 0xbf800000 : i == 1 ? 0x3f000000 : 0));
        write(fixture.types[3], 0x18 + i * 4, real_cpt ? (i == 1 ? 0x3f800000 : 0) :
              (i == 0 ? 0 : i == 1 ? 0x3f800000 : 0));
    }
    write(fixture.owner, 0x53c, 0x3f800000);
    write(fixture.owner, 0x540, 0x3f800000);
    write(fixture.owner, 0x544, 0x3f800000);
    write(fixture.device, 0x50, 0x100);
    write(fixture.device, 0xa0, 0x3f800000);
    write(fixture.device, 0xa4, 0x40400000);
    write(fixture.device, 0xa8, 0x40400000);
    write(fixture.device, 0xac, 0x40200000);
    const Word target[3] = {0x3e4ccccd,0x3ecccccd,0x3f19999a};
    const Word offset[3] = {0x3dcccccd,0x3e4ccccd,0x3e99999a};
    const Word previous[3] = {0x3f000000,0x3f19999a,0x3f333333};
    std::memcpy(fixture.device + 0xb0, target, 12);
    std::memcpy(fixture.device + 0xbc, offset, 12);
    std::memcpy(fixture.device + 0xc8, previous, 12);
}

static void run_eval(BYTE* image, const char* name, Word clock) {
    if (record_count == 32) { valid = false; return; }
    current = &records[record_count++];
    current->name = name;
    current->clock = milliseconds(clock);
    write(fixture.owner, 0xe4, current->clock);
    std::memcpy(current->before, fixture.device + 0xa0, sizeof(current->before));
    BYTE before_device[sizeof(fixture.device)], before_owner[sizeof(fixture.owner)];
    std::memcpy(before_device, fixture.device, sizeof(before_device));
    std::memcpy(before_owner, fixture.owner, sizeof(before_owner));
    current->before_status = status_word();
    using Eval = void (__thiscall *)(void*, Word);
    reinterpret_cast<Eval>(image + 0x234c0)(fixture.device, 0);
    current->status = status_word();
    std::memcpy(current->after, fixture.device + 0xa0, sizeof(current->after));
    // This routine may only update +0xbc..+0xc7 in the device.
    std::memcpy(before_device + 0xbc, fixture.device + 0xbc, 12);
    if (std::memcmp(before_device, fixture.device, sizeof(before_device)) ||
        std::memcmp(before_owner, fixture.owner, sizeof(before_owner))) valid = false;
    // The receiver and enable gates precede every mesh and submit call.
    const bool receiver = read(fixture.device, 0x38) != 0;
    const unsigned expected_count = !receiver ? 0 : fixture.enabled ? 5 : 2;
    if (current->count != expected_count) valid = false;
    if (current->count == expected_count && receiver) {
        const Event* e = current->events;
        if (e[0].kind != 1 || e[0].argument != 8 || e[1].kind != 2 ||
            e[1].argument != unsigned(fixture.enabled) ||
            std::memcmp(e[0].offset, current->before + 0x1c, 12) ||
            std::memcmp(e[1].offset, current->before + 0x1c, 12)) valid = false;
        if (fixture.enabled) {
            if (e[2].kind != 3 || e[2].argument != read(fixture.cpt[2], 8) ||
                e[3].kind != 3 || e[3].argument != read(fixture.cpt[3], 8) ||
                e[4].kind != 4 || e[4].argument != 0) valid = false;
            for (unsigned i = 2; i < 5; ++i)
                if (std::memcmp(e[i].offset, current->after + 0x1c, 12)) valid = false;
        }
    }
    current = nullptr;
}

static void check_offset(const Record& record, const Word (&expected)[3]) {
    if (std::memcmp(record.after + 0x1c, expected, sizeof(expected))) valid = false;
}

static void check_translation(const Record& record, Word expected) {
    if (record.count != 5 || record.events[4].kind != 4 ||
        record.events[4].matrix[3] != expected) valid = false;
}
static void run_setter(BYTE* image, Word clock, const Word* vector) {
    if (setter_count == 4) { valid = false; return; }
    SetterRecord& r = setters[setter_count++];
    r.before_record = record_count;
    r.clock = milliseconds(clock);
    std::memcpy(r.vector, vector, sizeof(r.vector));
    write(fixture.owner, 0xe4, milliseconds(clock));
    std::memcpy(r.before, fixture.device + 0xa0, sizeof(r.before));
    r.before_status = status_word();
    using Setter = void (__thiscall *)(void*, const Word*);
    reinterpret_cast<Setter>(image + 0x23ab0)(fixture.device, vector);
    r.status = status_word();
    std::memcpy(r.after, fixture.device + 0xa0, sizeof(r.after));
}

static void print_words(const Word* words, unsigned count) {
    for (unsigned i = 0; i < count; ++i) std::printf("%s%08x", i ? "," : "", words[i]);
}
static void print_record(const Record& r) {
    std::printf("CASE %s clock=%08x sw=%04x/%04x before=", r.name, r.clock,
                unsigned(r.before_status), unsigned(r.status));
    Word words[14];
    std::memcpy(words, r.before, sizeof(words)); print_words(words, 14);
    std::printf(" after=");
    std::memcpy(words, r.after, sizeof(words)); print_words(words, 14);
    std::printf(" events=%u\n", r.count);
    for (unsigned i = 0; i < r.count; ++i) {
        const Event& e = r.events[i];
        std::printf("  event=%u arg=%u sw=%04x time=%08x offset=", e.kind, e.argument,
                    unsigned(e.status), e.time);
        print_words(e.offset, 3);
        if (e.kind == 4) { std::printf(" matrix="); print_words(e.matrix, 16); }
        std::printf("\n");
    }
}
static void print_setter(const SetterRecord& r) {
    std::printf("SETTER clock=%08x sw=%04x/%04x vector=", r.clock,
                unsigned(r.before_status), unsigned(r.status));
    print_words(r.vector, 3);
    Word words[14];
    std::printf(" before="); std::memcpy(words, r.before, sizeof(words)); print_words(words, 14);
    std::printf(" after="); std::memcpy(words, r.after, sizeof(words)); print_words(words, 14);
    std::printf("\n");
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    std::setvbuf(stdout, nullptr, _IONBF, 0);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto control = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* image = reinterpret_cast<BYTE*>(load_gog_camera_image(control.c_str(), GogCameraImage::control));
    BYTE* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 4;
    const Word fast = read(image, 0x3b0a8);
    const auto* table = reinterpret_cast<const Word*>(fast);
    if (!table || table[0x18 / 4] != reinterpret_cast<Word>(ngi + 0x23fc0) ||
        table[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50)) return 5;
    std::printf("Control=%p Ngi32=%p fast18=23fc0 fast98=1df50\n", image, ngi);

    alignas(16) BYTE host[512];
    const uint16_t cw = 0x007f;
    __asm {
        fxsave host
        fninit
        fldcw cw
        mov eax, image
        add eax, 240c0h
        call eax
        mov eax, image
        add eax, 240e0h
        call eax
    }
    valid = true;
    check_cubic(image);
    auto prepare = [&](Word node_a, Word node_b, bool signed_zero, bool real_cpt) {
        reset(node_a, node_b, signed_zero, real_cpt);
        reset_fpu();
    };
    prepare(11, 8, false, true);
    run_eval(image, "ltw3_idle", 1125);
    const Word ltw3_cubic[3] = {0x3def3173, 0x3e6f3173, 0x3eb36517};
    check_offset(records[record_count - 1], ltw3_cubic);
    prepare(8, 7, true, true);
    write(fixture.device, 0xa4, 0x3f800000);
    run_eval(image, "mtw5_power1", 1125);
    prepare(11, 8, false, false);
    fixture.enabled = false;
    run_eval(image, "disabled", 1125);
    prepare(11, 8, false, false);
    pointer(fixture.device, 0x38, nullptr);
    run_eval(image, "no_receiver", 1125);
    prepare(11, 8, false, false);
    write(fixture.device, 0xd4, 1);
    run_eval(image, "active_start", 1000);
    run_eval(image, "active_112", 1112);
    run_eval(image, "active_224", 1224);
    run_eval(image, "active_late", 5000);
    prepare(11, 8, false, false);
    write(fixture.device, 0xa4, 0x7fc12345);
    run_eval(image, "nan_power", 1125);
    prepare(11, 8, false, false);
    write(fixture.device, 0xb0, 0x7fc12345);
    run_eval(image, "nan_target", 1125);
    prepare(11, 8, false, false);
    run_eval(image, "zero_base", 0);
    prepare(11, 8, false, false);
    write(fixture.device, 0xa0, 0x40400000);
    run_eval(image, "negative_base", 0);
    prepare(11, 8, false, true);
    std::memset(fixture.device + 0xb0, 0, 0x24);
    run_eval(image, "zero_offset_translation_a", 1000);
    check_translation(records[record_count - 1], 0x41200000);
    prepare(11, 8, false, true);
    std::memset(fixture.device + 0xb0, 0, 0x24);
    fixture.matrices[0][3] = 0x40a00000;
    run_eval(image, "zero_offset_translation_b", 1000);
    check_translation(records[record_count - 1], 0x40a00000);
    prepare(11, 8, false, false);
    std::memset(fixture.device + 0xb0, 0, 0x24);
    const Word high[3] = {0x3f800000,0xc0000000,0x40400000};
    const Word z_only[3] = {0,0,0x40000000};
    const Word low[3] = {0,0,0};
    run_setter(image, 112, high);
    run_eval(image, "linked_high_same", 112);
    const Word zero_offset[3] = {};
    check_offset(records[record_count - 1], zero_offset);
    run_eval(image, "linked_high_224", 224);
    run_setter(image, 336, z_only);
    run_eval(image, "linked_z_same", 336);
    run_eval(image, "linked_z_448", 448);
    run_setter(image, 560, low);
    run_eval(image, "linked_low_same", 560);
    run_eval(image, "linked_low_late", 2000);
    __asm fxrstor host

    for (unsigned i = 0; i < record_count; ++i) {
        for (unsigned j = 0; j < setter_count; ++j)
            if (setters[j].before_record == i) print_setter(setters[j]);
        print_record(records[i]);
    }
    std::printf("SUMMARY records=%u valid=%u\n", record_count, valid);
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return valid ? 0 : 6;
}
