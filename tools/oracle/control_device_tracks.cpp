// Control.dll 0x233d0, 0x21d50, 0x2d890 and 0x23480.
// Build in an x86 MSVC prompt with /std:c++20 /O2 /W4 /WX /MT /EHsc.
// Each binary stdin packet contains 51 little-endian DWORDs. The first is
// the initial binding base. Each of the two 25-word blocks contains a key,
// mode, 16 coefficient words, a row count (0..6), and six binding values.
// Each stdout packet contains two 86-word snapshots before and after INTO.
// A snapshot is end offset, key, mode, three clock words, ready byte, descriptor
// number, capacity, count, 16 coefficients and 12 five-word rows.
// A row is binding, current, previous, target and the low wrap byte.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Input = std::array<Word, 51>;
using Snapshot = std::array<Word, 86>;
using Output = std::array<Snapshot, 2>;
using Construct = BYTE* (__thiscall*)(BYTE*);
using Load = BYTE* (__thiscall*)(BYTE*, BYTE*, Word, Word);
using Into = BYTE* (__thiscall*)(BYTE*, Word, BYTE*);
using Destroy = BYTE* (__thiscall*)(BYTE*, Word);
constexpr Word canary = 0x5dabcdf9, binding_marker = 0x03948820;
constexpr unsigned device_bytes = 0xdc, record_words = 53;
static_assert(sizeof(void*) == 4 && sizeof(Input) == 204 && sizeof(Output) == 688);

template<class T> static Word address(T ptr) { return reinterpret_cast<Word>(ptr); }
static Word read(const BYTE* p, unsigned offset) {
    Word value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
static void write(BYTE* p, unsigned offset, Word value) {
    std::memcpy(p + offset, &value, sizeof(value));
}

struct Record {
    std::array<Word, 4 + record_words + 4> guarded{};
    BYTE* data() { return reinterpret_cast<BYTE*>(guarded.data() + 4); }
    void initialize(const Word* block, bool second) {
        guarded.fill(canary);
        Word* p = guarded.data() + 4;
        std::memset(p, 0, record_words * sizeof(Word));
        p[0] = 4; p[1] = block[0]; p[6] = block[1];
        std::memcpy(p + 11, block + 2, 16 * sizeof(Word));
        p[43] = block[18];
        std::memcpy(p + 44, block + 19, p[43] * sizeof(Word));
        // The trailer length follows the bindings. Its bytes are not aligned.
        if (p[1] & 1) {
            constexpr char first_text[] = "abc", second_text[] = "wxyz";
            BYTE* trailer = reinterpret_cast<BYTE*>(p + 44 + p[43]);
            const Word length = second ? 4 : 3;
            write(trailer, 0, length);
            std::memcpy(trailer + 4, second ? second_text : first_text, length + 1);
        }
    }
};

// Native code is allowed to use integer instructions, but this path must not
// change the x87 stack, flags, or MXCSR. Compare the architectural fields and
// all 80 register bytes, including empty registers.
static bool same_fp(const BYTE* a, const BYTE* b) {
    if (std::memcmp(a, b, 5) || std::memcmp(a + 24, b + 24, 4)) return false;
    for (unsigned i = 0; i < 8; ++i)
        if (std::memcmp(a + 32 + 16 * i, b + 32 + 16 * i, 10)) return false;
    return true;
}

static bool capture(Snapshot& out, BYTE* device, Record& record, BYTE* end, Word which) {
    BYTE* const start = record.data();
    const Word count_in_record = read(start, 0xac);
    const Word trailer_length = read(start, (44 + count_in_record) * 4);
    const Word expected_end = (45 + count_in_record) * 4 +
        (trailer_length ? trailer_length + 1 : 0);
    if (address(end) != address(start) + expected_end || read(device, 0x48) != address(start))
        return false;
    const Word count = read(device, 0x20);
    const Word capacity = read(device, 0x24);
    if (count > 12 || read(device, 0x28) != binding_marker) return false;
    const auto* rows = reinterpret_cast<const BYTE*>(read(device, 0x1c));
    if (count && !rows) return false;
    out[0] = expected_end; out[1] = read(device, 4); out[2] = read(device, 0x50);
    out[3] = read(device, 0x0c); out[4] = read(device, 0x10); out[5] = read(device, 0x14);
    out[6] = device[0x2c]; out[7] = which; out[8] = capacity; out[9] = count;
    for (unsigned i = 0; i < 16; ++i) out[10 + i] = read(device, 0x54 + 4 * i);
    for (unsigned i = 0; i < count; ++i) {
        for (unsigned j = 0; j < 4; ++j) out[26 + 5 * i + j] = read(rows, 20 * i + 4 * j);
        out[26 + 5 * i + 4] = rows[20 * i + 16];
    }
    return true;
}

static bool check_text(BYTE* device, Record& first, Word original_pointer) {
    BYTE* const record = first.data();
    const unsigned trailer = (44 + read(record, 0xac)) * 4;
    const Word length = read(record, trailer);
    const Word pointer = read(device, 0x30);
    if (pointer != original_pointer) return false;
    if (!length) return pointer == 0;
    return pointer && std::memcmp(reinterpret_cast<const void*>(pointer), record + trailer + 4,
                                  length + 1) == 0;
}

static bool run(BYTE* control, const Input& in, Output& out) {
    if (in[1 + 18] > 6 || in[26 + 18] > 6) return false;
    Record first, second;
    first.initialize(in.data() + 1, false); second.initialize(in.data() + 26, true);
    const auto first_before = first.guarded, second_before = second.guarded;
    alignas(16) std::array<BYTE, 16 + device_bytes + 16> guarded;
    guarded.fill(0xa5);
    BYTE* const device = guarded.data() + 16;
    alignas(16) std::array<Word, 0x5c4 / 4> owner{};
    std::array<Word, 9> slots;
    slots.fill(canary); slots[4] = address(device);
    owner[0x5bc / 4] = address(slots.data() + 4); owner[0x5c0 / 4] = 1;
    const auto owner_before = owner;
    const auto slots_before = slots;

    alignas(16) BYTE host[512], before[512], after[512];
    __asm fxsave host
    __asm fninit
    // Seed every physical register, then leave two live entries.
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fldz
    __asm fninit
    __asm fld1
    __asm fldpi
    __asm fxsave before

    const auto construct = reinterpret_cast<Construct>(control + 0x233d0);
    const auto load = reinterpret_cast<Load>(control + 0x21d50);
    const auto into = reinterpret_cast<Into>(control + 0x2d890);
    const auto destroy = reinterpret_cast<Destroy>(control + 0x23480);
    bool ok = construct(device) == device;
    __asm fxsave after
    ok = same_fp(before, after) && ok;
    write(device, 0x28, binding_marker);
    BYTE* const end1 = load(device, first.data(), in[0], 1);
    __asm fxsave after
    ok = same_fp(before, after) && ok;
    const bool first_ok = capture(out[0], device, first, end1, 1);
    const Word first_text_pointer = read(device, 0x30);
    ok = first_ok && check_text(device, first, first_text_pointer) && ok;
    if (first_ok) {
        BYTE* const end2 = into(reinterpret_cast<BYTE*>(owner.data()), 0, second.data());
        __asm fxsave after
        ok = same_fp(before, after) && ok;
        ok = capture(out[1], device, second, end2, 2) && ok;
        ok = check_text(device, first, first_text_pointer) && ok;
    }
    ok = destroy(device, 0) == device && ok;
    __asm fxsave after
    ok = same_fp(before, after) && ok;
    __asm fxrstor host

    for (unsigned i = 0; i < 16; ++i)
        if (guarded[i] != 0xa5 || guarded[16 + device_bytes + i] != 0xa5) ok = false;
    return ok && first.guarded == first_before && second.guarded == second_before &&
        owner == owner_before && slots == slots_before;
}

// Control.dll RVA 0xb210. The three input words are presence, component
// and record +4. Only a pointer to this guarded record or null can be used.
static int point_links(BYTE* control) {
    using Link = Word* (__thiscall*)(Word*, const Word*, Word);
    const auto link = reinterpret_cast<Link>(control + 0xb210);
    for (;;) {
        std::array<Word, 3> in;
        const auto size = std::fread(in.data(), 1, sizeof(in), stdin);
        if (!size && std::feof(stdin)) break;
        if (size != sizeof(in) || in[0] > 1) return 4;
        std::array<Word, 11> record;
        record.fill(canary);
        record[2] = in[2];
        const auto previous = record;
        const Word* source = in[0] ? &record[1] : nullptr;
        std::array<Word, 5> out;
        out.fill(canary);
        alignas(16) BYTE before[512], after[512];
        __asm fxsave before
        Word* result = link(&out[1], source, in[1]);
        __asm fxsave after
        if (result != &out[1] || out[0] != canary || out[4] != canary ||
            out[1] != address(source) || record != previous || !same_fp(before, after)) return 5;
        out[1] = out[1] != 0;
        if (std::fwrite(&out[1], 1, 12, stdout) != 12) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 2 && argc != 3) || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const auto module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) return 3;
    if (argc == 3) {
        const int status = std::wcscmp(argv[2], L"--point-links") == 0
            ? point_links(reinterpret_cast<BYTE*>(module)) : 2;
        FreeLibrary(module);
        return status;
    }
    Input in;
    for (;;) {
        const size_t count = std::fread(in.data(), 1, sizeof(in), stdin);
        if (!count && std::feof(stdin)) break;
        Output out{};
        if (count != sizeof(in) || !run(reinterpret_cast<BYTE*>(module), in, out)) {
            std::fprintf(stderr, "invalid device-track packet or native state\n");
            return 4;
        }
        if (std::fwrite(out.data(), 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) == 0 ? 0 : 6;
}
