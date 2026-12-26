// Native AniMesh pose-state fixtures. The original image is mapped without
// resolving imports. All object bytes and x87 state are captured at the ABI.
// x86 Native Tools, repository root:
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_pose.cpp /Fo:target/oracle/animesh_pose.obj /Fe:target/oracle/animesh_pose.exe
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
static constexpr uint16_t control = 0x007f;
static constexpr Word seed = 0x3f812345;
static constexpr unsigned row_size = 0x130;
static constexpr unsigned row_count = 4;

static Word read_word(const BYTE* p, unsigned offset) {
    Word value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
static void write_word(BYTE* p, unsigned offset, Word value) {
    std::memcpy(p + offset, &value, sizeof(value));
}
static uint16_t read_half(const BYTE* p, unsigned offset) {
    uint16_t value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}

// FNSAVE uses the 32-bit, 108-byte x87 format. Restore immediately so a
// snapshot preserves the live stack and all exception flags for the call.
struct FpuImage { BYTE bytes[108]; };
static void save_fpu(FpuImage& image) {
    BYTE* p = image.bytes;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
    }
}
static void initialize_fpu() {
    __asm {
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw control
        fld dword ptr seed
    }
}

#pragma warning(push)
#pragma warning(disable: 4324)
struct alignas(16) Fixture {
    BYTE before[16], mesh[0x210], between[16];
    BYTE rows[row_count][row_size], after[16];
};
#pragma warning(pop)

static const Word normal_pairs[4] = {0x3e800000, 0x3f000000, 0x3f400000, 0x3f800000};
static const BYTE valid_bytes[row_count] = {0xa1, 0xb2, 0xc3, 0xd4};

static void reset(Fixture& f, const Word (&pairs)[4], Word alpha, Word weight,
                  const Word (&flags)[row_count], Word count = row_count) {
    std::memset(&f, 0xa5, sizeof(f));
    for (unsigned i = 0; i < 4; ++i) write_word(f.mesh, 0x1e4 + 4 * i, pairs[i]);
    write_word(f.mesh, 0x1f4, alpha);
    write_word(f.mesh, 0x1f8, weight);
    f.mesh[0x1fc] = 0x53;
    write_word(f.mesh, 0x1a8, reinterpret_cast<Word>(f.rows));
    write_word(f.mesh, 0x1ac, count);
    for (unsigned i = 0; i < row_count; ++i) {
        write_word(f.rows[i], 0x14, flags[i]);
        f.rows[i][0x110] = valid_bytes[i];
    }
}

// Independently construct the allowed writes, preserving every guard byte.
static void invalidate_expected(Fixture& f, Word index) {
    if (index == 0xffffffff) {
        const Word count = read_word(f.mesh, 0x1ac);
        for (Word i = 0; i < count; ++i)
            if (!(read_word(f.rows[i], 0x14) & 0x0c)) f.rows[i][0x110] = 0;
    } else {
        f.rows[index][0x110] = 0;
    }
    f.mesh[0x1fc] = 1;
}

static void print_bytes(const BYTE* bytes, unsigned size) {
    for (unsigned i = 0; i < size; ++i) std::printf("%02x", unsigned(bytes[i]));
}
static void print_fpu(const char* name, const FpuImage& image) {
    std::printf(" %s=cw%04x/sw%04x/tag%04x/regs", name,
                unsigned(read_half(image.bytes, 0)), unsigned(read_half(image.bytes, 4)),
                unsigned(read_half(image.bytes, 8)));
    // FIP/FDP and selector bytes depend on ASLR and the caller's stack.
    print_bytes(image.bytes + 28, 80);
}

// Frozen from the GOG image with the seeded live ST(0). Empty register
// payloads are initialized to zero before each independent case.
struct FpuGolden { const char* name; uint16_t status; uint64_t significand; uint16_t exponent; };
static const FpuGolden fpu_goldens[] = {
    {"same_alpha_new_weight", 0x7800, 0x8000000000000000ULL, 0x3ffd},
    {"positive_zero_negative_zero", 0x7800, 0, 0},
    {"negative_zero_positive_zero", 0x7800, 0, 0x8000},
    {"new_qnan", 0x7d01, 0x8000000000000000ULL, 0x3ffd},
    {"new_snan", 0x7d01, 0x8000000000000000ULL, 0x3ffd},
    {"old_qnan", 0x7d01, 0xc543210000000000ULL, 0x7fff},
    {"old_snan", 0x7d01, 0xc543210000000000ULL, 0x7fff},
    {"adjacent_equal_pairs", 0x7800, 0x8000000000000000ULL, 0x3ffe},
    {"positive_subnormal", 0x7802, 0x8000000000000000ULL, 0x3ffe},
    {"negative_subnormal", 0x7802, 0x8000000000000000ULL, 0x3ffe},
    {"alpha_zero_first_diff", 0x3900, 0x8000000000000000ULL, 0x3ffd},
    {"alpha_one_second_diff", 0x3900, 0x8000000000000000ULL, 0x3ffe},
    {"both_pairs_equal", 0x7800, 0x8000000000000000ULL, 0x3ffe},
    {"first_unordered_second_diff", 0x3901, 0x8000000000000000ULL, 0x3ffe},
    {"first_diff_skips_snan", 0x3900, 0x8000000000000000ULL, 0x3ffd},
    {"invalidate_empty", 0x3900, 0x8000000000000000ULL, 0x3ffd},
    {"pair_diff_0", 0x3800, 0x8000000000000000ULL, 0x3ffd},
    {"pair_diff_1", 0x3900, 0x8000000000000000ULL, 0x3ffe},
    {"pair_diff_2", 0x3900, 0xc000000000000000ULL, 0x3ffe},
    {"pair_diff_3", 0x3800, 0x8000000000000000ULL, 0x3fff},
    {"pair_equal", 0x7800, 0x8000000000000000ULL, 0x3fff},
    {"pair_unordered_new", 0x7d01, 0x8000000000000000ULL, 0x3fff},
    {"pair_unordered_old", 0x7d01, 0xc543210000000000ULL, 0x7fff},
    {"pair_diff_skips_snan", 0x3900, 0x8000000000000000ULL, 0x3ffd},
    {"pair_signed_zeros", 0x7800, 0, 0x8000},
    {"linked_pairs", 0x3800, 0x8000000000000000ULL, 0x3ffe},
    {"linked_alpha", 0x7800, 0x8000000000000000ULL, 0x3ffe},
    {"invalidate_all_mixed", 0x3800, 0, 0},
    {"invalidate_all_plain", 0x3800, 0, 0},
    {"invalidate_all_empty", 0x3800, 0, 0},
    {"invalidate_0", 0x3800, 0, 0}, {"invalidate_1", 0x3800, 0, 0},
    {"invalidate_2", 0x3800, 0, 0}, {"invalidate_3", 0x3800, 0, 0},
};
static bool check_fpu(const char* name, const FpuImage& before, const FpuImage& after) {
    for (const auto& g : fpu_goldens) {
        if (std::strcmp(name, g.name)) continue;
        BYTE regs[80]{};
        const uint64_t live_significand = 0x8123450000000000ULL;
        const uint16_t live_exponent = 0x3fff;
        std::memcpy(regs, &live_significand, 8);
        std::memcpy(regs + 8, &live_exponent, 2);
        std::memcpy(regs + 70, &g.significand, 8);
        std::memcpy(regs + 78, &g.exponent, 2);
        return read_half(before.bytes, 0) == control && read_half(before.bytes, 4) == 0x3800 &&
               read_half(before.bytes, 8) == 0x3fff && read_half(after.bytes, 0) == control &&
               read_half(after.bytes, 4) == g.status && read_half(after.bytes, 8) == 0x3fff &&
               !std::memcmp(after.bytes + 28, regs, sizeof(regs));
    }
    return false;
}
static bool report(const char* name, const Fixture& actual, const Fixture& expected,
                   const FpuImage& before, const FpuImage& after, bool preserve_fpu = false) {
    const bool memory_ok = std::memcmp(&actual, &expected, sizeof(actual)) == 0;
    // The seeded ST(0) remains live across these calls. Compare its 80-bit
    // representation and the stack tags, including the saved control word.
    const bool live_ok = read_half(before.bytes, 0) == read_half(after.bytes, 0) &&
                         read_half(before.bytes, 8) == read_half(after.bytes, 8) &&
                         !std::memcmp(before.bytes + 28, after.bytes + 28, 10);
    const bool golden_ok = check_fpu(name, before, after);
    std::printf("CASE %s memory=%u live=%u golden=%u words=", name, unsigned(memory_ok),
                unsigned(live_ok), unsigned(golden_ok));
    for (unsigned i = 0; i < 6; ++i)
        std::printf("%s%08x", i ? "," : "", read_word(actual.mesh, 0x1e4 + 4 * i));
    std::printf(" dirty=%02x valid=", unsigned(actual.mesh[0x1fc]));
    for (unsigned i = 0; i < row_count; ++i) std::printf("%02x", unsigned(actual.rows[i][0x110]));
    print_fpu("before", before);
    print_fpu("after", after);
    std::printf("\n");
    const bool unchanged = !preserve_fpu || !std::memcmp(&before, &after, sizeof(before));
    return memory_ok && live_ok && golden_ok && unchanged;
}

using SetAlpha = void (__stdcall *)(void*, Word, Word);
using SetPairs = void (__stdcall *)(void*, const Word*, const Word*);
using Invalidate = void (__thiscall *)(void*, Word);

// Fixed little-endian x86 wire layout for the standalone differential runner.
struct StdioRequest {
    Word op, args[4];
    uint16_t status, tags;
    BYTE st[80], mesh[0x210], rows[row_count][row_size];
};
struct StdioResponse {
    uint16_t control, status, tags, reserved;
    BYTE st[80], mesh[0x210], rows[row_count][row_size];
};
static_assert(sizeof(StdioRequest) == 0x738);
static_assert(sizeof(StdioResponse) == 0x728);

static void restore_fpu(const FpuImage& image) {
    const BYTE* p = image.bytes;
    __asm {
        mov eax, p
        frstor [eax]
    }
}
static bool guard_intact(const BYTE* guard, unsigned length) {
    for (unsigned i = 0; i < length; ++i) if (guard[i] != 0xa5) return false;
    return true;
}
static bool stdio_case(const StdioRequest& request, StdioResponse& response,
                       SetAlpha alpha, SetPairs pairs) {
    const Word count = read_word(request.mesh, 0x1ac);
    const bool empty = request.tags == 0xffff && (request.status & 0x3800) == 0;
    const bool live = request.tags == 0x3fff && (request.status & 0x3800) == 0x3800;
    const uint16_t live_exponent = read_half(request.st, 8) & 0x7fff;
    const bool finite_live = live_exponent != 0 && live_exponent != 0x7fff && (request.st[7] & 0x80);
    if (request.op > 1 || (request.op == 0 && (request.args[2] || request.args[3])) ||
        read_word(request.mesh, 0x1a8) || count > row_count || (!empty && !live) || (live && !finite_live) ||
        (request.status & ~0x7f3fU)) return false;

    Fixture f;
    std::memset(&f, 0xa5, sizeof(f));
    std::memcpy(f.mesh, request.mesh, sizeof(f.mesh));
    std::memcpy(f.rows, request.rows, sizeof(f.rows));
    const Word rows = reinterpret_cast<Word>(f.rows);
    write_word(f.mesh, 0x1a8, rows);

    FpuImage initial{};
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &request.status, 2);
    std::memcpy(initial.bytes + 8, &request.tags, 2);
    std::memcpy(initial.bytes + 28, request.st, sizeof(request.st));
    restore_fpu(initial);
    if (request.op == 0) alpha(f.mesh, request.args[0], request.args[1]);
    else pairs(f.mesh, request.args, request.args + 2);
    FpuImage result{};
    save_fpu(result);
    if (read_word(f.mesh, 0x1a8) != rows || !guard_intact(f.before, sizeof(f.before)) ||
        !guard_intact(f.between, sizeof(f.between)) || !guard_intact(f.after, sizeof(f.after)))
        return false;
    write_word(f.mesh, 0x1a8, 0);
    std::memset(&response, 0, sizeof(response));
    response.control = read_half(result.bytes, 0);
    response.status = read_half(result.bytes, 4);
    response.tags = read_half(result.bytes, 8);
    std::memcpy(response.st, result.bytes + 28, sizeof(response.st));
    std::memcpy(response.mesh, f.mesh, sizeof(response.mesh));
    std::memcpy(response.rows, f.rows, sizeof(response.rows));
    return true;
}
static int run_stdio(SetAlpha alpha, SetPairs pairs) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 4;
    for (;;) {
        StdioRequest request;
        const size_t length = std::fread(&request, 1, sizeof(request), stdin);
        if (!length) return std::ferror(stdin) ? 5 : std::fflush(stdout) ? 6 : 0;
        if (length != sizeof(request)) return 7;
        StdioResponse response;
        if (!stdio_case(request, response, alpha, pairs)) return 8;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 9;
    }
}

enum class Change { None, Store, Invalidate };

static bool alpha_case(SetAlpha fn, const char* name, const Word (&pairs)[4],
                       Word old_alpha, Word new_alpha, Word new_weight, Change change,
                       const Word (&flags)[row_count], Word count = row_count) {
    Fixture f{}, expected{};
    reset(f, pairs, old_alpha, 0x3eaaaaab, flags, count);
    std::memcpy(&expected, &f, sizeof(f));
    if (change != Change::None) {
        write_word(expected.mesh, 0x1f4, new_alpha);
        write_word(expected.mesh, 0x1f8, new_weight);
    }
    if (change == Change::Invalidate) invalidate_expected(expected, 0xffffffff);
    initialize_fpu();
    FpuImage before{}, after{};
    save_fpu(before);
    fn(f.mesh, new_alpha, new_weight);
    save_fpu(after);
    return report(name, f, expected, before, after);
}

static bool pairs_step(SetPairs fn, Fixture& f, Fixture& expected, const char* name,
                       const Word* next, bool change) {
    if (change) {
        for (unsigned i = 0; i < 4; ++i) write_word(expected.mesh, 0x1e4 + 4 * i, next[i]);
        invalidate_expected(expected, 0xffffffff);
    }
    FpuImage before{}, after{};
    save_fpu(before);
    fn(f.mesh, next, next + 2);
    save_fpu(after);
    return report(name, f, expected, before, after);
}

static bool pairs_case(SetPairs fn, const char* name, const Word (&old)[4],
                       const Word (&next)[4], bool change, const Word (&flags)[row_count]) {
    Fixture f{}, expected{};
    reset(f, old, 0x3e800000, 0x3eaaaaab, flags);
    std::memcpy(&expected, &f, sizeof(f));
    initialize_fpu();
    return pairs_step(fn, f, expected, name, next, change);
}

static bool invalidate_case(Invalidate fn, const char* name, Word index,
                            const Word (&flags)[row_count], Word count) {
    Fixture f{}, expected{};
    reset(f, normal_pairs, 0x3e800000, 0x3eaaaaab, flags, count);
    std::memcpy(&expected, &f, sizeof(f));
    invalidate_expected(expected, index);
    initialize_fpu();
    FpuImage before{}, after{};
    save_fpu(before);
    fn(f.mesh, index);
    save_fpu(after);
    return report(name, f, expected, before, after, true);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--stdio"))) return 1;
    const HMODULE image = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!image) return 2;
    BYTE* base = reinterpret_cast<BYTE*>(image);
    const auto alpha = reinterpret_cast<SetAlpha>(base + 0x5890);
    const auto pairs = reinterpret_cast<SetPairs>(base + 0x58f0);
    const auto invalidate = reinterpret_cast<Invalidate>(base + 0xa2a0);
    if (argc == 3) {
        const int result = run_stdio(alpha, pairs);
        FreeLibrary(image);
        return result;
    }
    static const Word mixed[4] = {0, 4, 8, 12};
    static const Word all_plain[4] = {0, 0x10, 0x20, 0x40};
    static const Word equal_first[4] = {0x3e800000,0x3e800000,0x3f000000,0x3f000000};
    static const Word diff_first[4] = {0x3e800000,0x3f000000,0x3f000000,0x3f000000};
    static const Word diff_second[4] = {0x3e800000,0x3e800000,0x3f000000,0x3f400000};
    static const Word nan_first[4] = {0x7fc12345,0x3e800000,0x3f000000,0x3f400000};
    static const Word snan_late[4] = {0x3e800000,0x3f000000,0x7f812345,0x3f400000};

    alignas(16) BYTE host[512];
    __asm fxsave host
    bool ok = true;
    struct AlphaVector {
        const char* name;
        const Word* phases;
        Word old_alpha, next_alpha, weight;
        Change change;
        const Word* flags;
        Word count;
    };
    const AlphaVector vectors[] = {
        {"same_alpha_new_weight", diff_first, 0x3e800000,0x3e800000,0x3f600000,Change::None,mixed,4},
        {"positive_zero_negative_zero", diff_first, 0,0x80000000,0x3f600000,Change::None,mixed,4},
        {"negative_zero_positive_zero", diff_first, 0x80000000,0,0x3f600000,Change::None,mixed,4},
        {"new_qnan", diff_first, 0x3e800000,0x7fc12345,0x3f600000,Change::None,mixed,4},
        {"new_snan", diff_first, 0x3e800000,0x7f812345,0x3f600000,Change::None,mixed,4},
        {"old_qnan", diff_first, 0x7fc54321,0x3e800000,0x3f600000,Change::None,mixed,4},
        {"old_snan", diff_first, 0x7f854321,0x3e800000,0x3f600000,Change::None,mixed,4},
        {"adjacent_equal_pairs", equal_first, 0x3e800000,0x3e800001,0x3f600000,Change::Store,mixed,4},
        {"positive_subnormal", equal_first, 0,1,0x3f600000,Change::Store,mixed,4},
        {"negative_subnormal", equal_first, 0,0x80000001,0x3f600000,Change::Store,mixed,4},
        {"alpha_zero_first_diff", diff_first, 0x3f800000,0,0,Change::Invalidate,mixed,4},
        {"alpha_one_second_diff", diff_second, 0,0x3f800000,0x3f800000,Change::Invalidate,all_plain,4},
        {"both_pairs_equal", equal_first, 0,0x3f000000,0x3f800000,Change::Store,mixed,4},
        {"first_unordered_second_diff", nan_first, 0,0x3f000000,0x3f800000,Change::Invalidate,mixed,4},
        {"first_diff_skips_snan", snan_late, 0,0x3f000000,0x3f800000,Change::Invalidate,mixed,4},
        {"invalidate_empty", diff_first, 0,0x3f000000,0x3f800000,Change::Invalidate,mixed,0},
    };
    for (const auto& v : vectors) {
        Word phases[4], flags[4];
        std::memcpy(phases, v.phases, sizeof(phases));
        std::memcpy(flags, v.flags, sizeof(flags));
        ok &= alpha_case(alpha, v.name, phases, v.old_alpha, v.next_alpha, v.weight,
                         v.change, flags, v.count);
    }
    static const char* const positions[4] = {"pair_diff_0", "pair_diff_1", "pair_diff_2", "pair_diff_3"};
    for (unsigned i = 0; i < 4; ++i) {
        Word next[4];
        std::memcpy(next, normal_pairs, sizeof(next));
        next[i] ^= 0x00800000;
        ok &= pairs_case(pairs, positions[i], normal_pairs, next, true, mixed);
    }
    ok &= pairs_case(pairs, "pair_equal", normal_pairs, normal_pairs, false, mixed);
    const Word unordered[4] = {0x7fc12345,0x7f812345,0x7fc54321,0x7f854321};
    ok &= pairs_case(pairs, "pair_unordered_new", normal_pairs, unordered, false, mixed);
    ok &= pairs_case(pairs, "pair_unordered_old", unordered, normal_pairs, false, mixed);
    const Word early[4] = {0x3f000000,0x7f812345,0x7fc12345,0x3f800000};
    ok &= pairs_case(pairs, "pair_diff_skips_snan", normal_pairs, early, true, mixed);
    const Word signed_zeros[4] = {0,0x80000000,0,0x80000000};
    const Word opposite_zeros[4] = {0x80000000,0,0x80000000,0};
    ok &= pairs_case(pairs, "pair_signed_zeros", signed_zeros, opposite_zeros, false, mixed);

    Fixture f{}, expected{};
    reset(f, normal_pairs, 0x3e800000, 0x3eaaaaab, mixed);
    std::memcpy(&expected, &f, sizeof(f));
    initialize_fpu();
    ok &= pairs_step(pairs, f, expected, "linked_pairs", equal_first, true);
    write_word(expected.mesh, 0x1f4, 0x3f000000);
    write_word(expected.mesh, 0x1f8, 0x3f400000);
    FpuImage before{}, after{};
    save_fpu(before);
    alpha(f.mesh, 0x3f000000, 0x3f400000);
    save_fpu(after);
    ok &= report("linked_alpha", f, expected, before, after);
    ok &= invalidate_case(invalidate, "invalidate_all_mixed", 0xffffffff, mixed, 4);
    ok &= invalidate_case(invalidate, "invalidate_all_plain", 0xffffffff, all_plain, 4);
    ok &= invalidate_case(invalidate, "invalidate_all_empty", 0xffffffff, mixed, 0);
    for (Word i = 0; i < 4; ++i) {
        static const char* const names[4] = {"invalidate_0", "invalidate_1", "invalidate_2", "invalidate_3"};
        ok &= invalidate_case(invalidate, names[i], i, mixed, 4);
    }
    __asm fxrstor host
    std::printf("SUMMARY valid=%u\n", unsigned(ok));
    FreeLibrary(image);
    return ok ? 0 : 3;
}
