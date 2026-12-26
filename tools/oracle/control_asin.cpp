// Build x86 with MSVC /std:c++17 /Od /EHsc. Pass Control.dll, optionally --vectors.
// Without --vectors, stdin and stdout carry fixed-size binary packets.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Image {
    Word control, status, tags, pointers[4];
    BYTE st[80];
};
struct Request {
    Word kind, control, errno_seed;
    std::uint16_t status, tags;
    Word mxcsr;
    BYTE st[80]; // Logical ST(0)..ST(7), including empty-register residue.
};
struct State {
    std::uint16_t control, status, tags, reserved;
    BYTE st[80];
};
struct Response {
    State before, after;
    Word errno_before, errno_after, fastflag, scalar;
    Word mxcsr_before, mxcsr_after;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Image) == 108 && sizeof(Request) == 100);
static_assert(sizeof(State) == 88 && sizeof(Response) == 200);

static void pack(State& dst, const Image& src) {
    dst.control = static_cast<std::uint16_t>(src.control);
    dst.status = static_cast<std::uint16_t>(src.status);
    dst.tags = static_cast<std::uint16_t>(src.tags);
    dst.reserved = 0;
    std::memcpy(dst.st, src.st, sizeof(dst.st));
}

static bool run(BYTE* image, const Request& request, Response& result) {
    // Only masked exceptions, defined precision modes, and at most three
    // occupied input registers are admitted. The first occupied register is ST(0).
    const Word cw = request.control;
    if (request.kind > 1 || (cw & 0x3f) != 0x3f || (cw & 0x300) == 0x100 ||
        (cw & ~0x0f7fu) != 0 || cw > 0x0f7f ||
        (request.mxcsr & ~0xe03fu) != 0x1f80u) return false;
    const Word top = (request.status >> 11) & 7;
    unsigned depth = 0;
    for (unsigned i = 0; i < 8; ++i) {
        const Word tag = (request.tags >> (2 * ((top + i) & 7))) & 3;
        if (tag == 3) continue;
        if (i != depth) return false;
        ++depth;
    }
    if (depth < 1 || depth > 3) return false;
    auto& errno_cell = *reinterpret_cast<Word*>(image + 0x4957c);
    result.fastflag = *reinterpret_cast<const Word*>(image + 0x49550);
    const Word old_errno = errno_cell;
    errno_cell = request.errno_seed;
    result.errno_before = errno_cell;
    alignas(16) Image initial{}, before{}, after{};
    initial.control = cw; initial.status = request.status; initial.tags = request.tags;
    std::memcpy(initial.st, request.st, sizeof(initial.st));
    alignas(16) BYTE saved[512];
    const BYTE* entry = image + (request.kind ? 0x33680 : 0x331f0);
    const Word mxcsr = request.mxcsr;
    Word scalar, mxcsr_before, mxcsr_after;
    __asm {
        fxsave saved
        frstor initial
        fnsave before
        frstor before
        ldmxcsr mxcsr
        stmxcsr mxcsr_before
        call entry
        stmxcsr mxcsr_after
        fnsave after
        frstor after
        fst dword ptr [scalar]
        fxrstor saved
    }
    result.errno_after = errno_cell;
    errno_cell = old_errno;
    pack(result.before, before); pack(result.after, after);
    result.scalar = scalar; // Additional observation after the full state capture.
    result.mxcsr_before = mxcsr_before; result.mxcsr_after = mxcsr_after;
    return true;
}

// Encode directly, so loading a C++ floating value cannot quiet a NaN or
// round an extended neighbour of 1 to binary64 before the test.
static std::array<BYTE, 10> extended(std::uint16_t exponent, std::uint64_t significand) {
    std::array<BYTE, 10> out{};
    std::memcpy(out.data(), &significand, 8);
    std::memcpy(out.data() + 8, &exponent, 2);
    return out;
}
static void print_state(const char* label, const State& s) {
    std::printf(" %s=%04x/%04x/%04x/", label, s.control, s.status, s.tags);
    for (BYTE b : s.st) std::printf("%02x", b);
}
static int vectors(BYTE* image) {
    struct Value { std::uint16_t exponent; std::uint64_t significand; };
    constexpr Value values[] = {
        {0, 0}, {0x0000, 1}, {0x0000, 0x7fffffffffffffffULL},
        {0x0001, 0x8000000000000000ULL}, // smallest normal extended
        {0x3bcd, 0x8000000000000000ULL}, // binary64 minimum subnormal
        {0x3ffe, 0x8000000000000000ULL}, // 0.5
        {0x3ffe, 0xc000000000000000ULL}, // 0.75
        {0x3ffe, 0xfffffffffffff800ULL}, // binary64 predecessor of 1
        {0x3ffe, 0xffffffffffffffffULL}, // extended predecessor of 1
        {0x3fff, 0x8000000000000000ULL}, // 1
        {0x3fff, 0x8000000000000001ULL}, // extended successor of 1
        {0x3fff, 0x8000000000000800ULL}, // binary64 successor of 1
        {0x4000, 0x8000000000000000ULL}, // 2
        {0x7fff, 0x8000000000000000ULL}, // infinity
        {0x7fff, 0xc000000000000123ULL}, // quiet NaN
        {0x7fff, 0x8000000000000123ULL}, // signalling NaN
    };
    constexpr Word precisions[] = {0, 0x200, 0x300};
    constexpr Word mxcsrs[] = {0x1f80, 0x1fbf, 0x3f80, 0x5f80, 0x7f80, 0x9f80};
    for (Word kind = 0; kind < 2; ++kind)
        for (Word pc : precisions) for (Word rc = 0; rc < 4; ++rc)
            for (unsigned depth = 1; depth <= 3; ++depth)
            for (unsigned sticky = 0; sticky < 2; ++sticky)
            for (unsigned index = 0; index < std::size(values); ++index)
            for (unsigned sign = 0; sign < 2; ++sign) {
                Request q{}; q.kind = kind; q.control = 0x7f | pc | (rc << 10);
                q.errno_seed = 0x11223344;
                const unsigned top = (index + depth * 3 + sign) & 7;
                q.status = static_cast<std::uint16_t>((top << 11) | (sticky ? 0x20 : 0) |
                    ((index & 1) ? 0x4500 : 0));
                q.mxcsr = mxcsrs[(index + depth + sticky + sign) % std::size(mxcsrs)];
                q.tags = 0xffff;
                for (unsigned i = 0; i < depth; ++i) {
                    const auto exp = i ? (i == 1 ? 0x3ffe : 0xbffe) : values[index].exponent | (sign << 15);
                    const auto sig = i ? (i == 1 ? 0xa000000000000000ULL : 0xc000000000000000ULL) : values[index].significand;
                    const auto value = extended(static_cast<std::uint16_t>(exp), sig);
                    std::memcpy(q.st + i * 10, value.data(), 10);
                    const unsigned tag = i ? 0 : values[index].exponent == 0 ?
                        (values[index].significand ? 2 : 1) : values[index].exponent == 0x7fff ? 2 : 0;
                    const unsigned shift = 2 * ((top + i) & 7);
                    q.tags = static_cast<std::uint16_t>((q.tags & ~(3u << shift)) | (tag << shift));
                }
                Response result{};
                if (!run(image, q, result)) return 5;
                std::printf("kind=%u cw=%04x input=%04x:%016llx depth=%u sticky=%u fast=%08x errno=%08x/%08x mxcsr=%08x/%08x scalar=%08x",
                    kind, q.control, values[index].exponent | (sign << 15), values[index].significand,
                    depth, sticky, result.fastflag, result.errno_before, result.errno_after,
                    result.mxcsr_before, result.mxcsr_after, result.scalar);
                print_state("before", result.before); print_state("after", result.after);
                std::printf("\n");
            }
    return 0;
}
int wmain(int argc, wchar_t** argv) {
    if (argc < 2 || argc > 3) return 2;
    const auto image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (argc == 3) return std::wcscmp(argv[2], L"--vectors") == 0 ? vectors(image) : 2;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request q;
        const size_t n = std::fread(&q, 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) break;
        Response result{};
        if (n != sizeof(q) || !run(image, q, result) ||
            std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 5;
    }
    return 0;
}
