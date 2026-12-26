// Native x86 Terrain landscape face and ray fixtures. All pointers in replies
// are normalized to the fixture's separate address ranges.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using B = std::uint8_t;
static void check_at(bool ok, int line) {
    if (!ok) { std::fprintf(stderr, "landscape ray fixture check failed at %d\n", line); std::abort(); }
}
#define check(ok) check_at((ok), __LINE__)
static W ptr(const void* p) { return reinterpret_cast<W>(p); }
static void put(void* p, unsigned offset, W value) {
    std::memcpy(static_cast<B*>(p) + offset, &value, sizeof(value));
}
static void put16(void* p, unsigned offset, std::uint16_t value) {
    std::memcpy(static_cast<B*>(p) + offset, &value, sizeof(value));
}
struct FpuImage { W control, status, tags, pointers[4]; B registers[80]; };
struct FaceReply { W eax, status, tags; B registers[80]; W low[34], high[82]; };
static_assert(sizeof(void*) == 4 && sizeof(FpuImage) == 108 && sizeof(FaceReply) == 556);
static bool bit(W x, unsigned n) { return (x & (1u << n)) != 0; }

struct FaceFixture {
    std::array<W, 0x7b48 / 4> object;
    std::array<std::array<B, 28>, 2> faces;
    struct Entry { W face, group; } directory[2];
    W position[8][4], normals[8], aux[8][2], uv0[8][2], uv1[8][2], external[3];
};

static W normalize(W value, const FaceFixture& f) {
    struct Range { const void* start; W size, base; };
    const Range ranges[] = {
        {f.object.data(), sizeof(f.object), 0x10000000},
        {f.directory, sizeof(f.directory), 0x20000000},
        {f.faces.data(), sizeof(f.faces), 0x30000000},
        {f.position, sizeof(f.position), 0x40000000},
        {f.normals, sizeof(f.normals), 0x50000000},
        {f.aux, sizeof(f.aux), 0x60000000},
        {f.uv0, sizeof(f.uv0), 0x70000000},
        {f.uv1, sizeof(f.uv1), 0x80000000},
        {f.external, sizeof(f.external), 0x90000000},
    };
    for (const auto& r : ranges) {
        const W start = ptr(r.start);
        if (value >= start && value - start < r.size) return r.base + (value - start);
    }
    return value;
}

static W face_flags(W scenario) {
    constexpr W bits[7] = {1, 2, 4, 8, 0x40, 0x100, 0x2000};
    W flags = bit(scenario, 7) ? 0x800010b0u & ~0x214fu : 0;
    for (unsigned i = 0; i < 7; ++i) if (bit(scenario, i)) flags |= bits[i];
    return flags;
}

static bool face(const B* image, W scenario, FaceReply& reply) {
    FaceFixture f{};
    for (W i = 0; i < f.object.size(); ++i) f.object[i] = 0x5a000000 | i;
    for (W i = 0; i < 8; ++i) {
        for (W axis = 0; axis < 4; ++axis) f.position[i][axis] = 0x3f000000 + i*0x10000 + axis*0x100;
        f.normals[i] = 0x7f008080u ^ (i * 0x07050301u);
        f.aux[i][0] = 0xabc00000 | i; f.aux[i][1] = 0xdef00000 | i;
        f.uv0[i][0] = (0x1234u + i) | ((0xfedcu - i) << 16); f.uv0[i][1] = 0xabcdef00 | i;
        f.uv1[i][0] = (0x8000u + i) | ((0x7fffu - i) << 16); f.uv1[i][1] = 0x98765400 | i;
    }
    f.external[0] = 0x3f000000; f.external[1] = 0xbf800000; f.external[2] = 0x40000000;
    if (bit(scenario, 11)) {
        f.position[1][0] = 0x7fc12345; f.position[2][1] = 0x80000000; f.position[3][2] = 1;
        f.external[0] = 0x7f800001; f.external[2] = 0x80000000;
    }
    for (W i = 0; i < 2; ++i) {
        B* p = f.faces[i].data();
        put(p, 0, 0x01020304 + i); p[4] = static_cast<B>(0x39 + i); p[5] = static_cast<B>(0xa5 + i);
        put16(p, 8, static_cast<std::uint16_t>(i ? 0 : 1)); put16(p, 10, 2); put16(p, 12, static_cast<std::uint16_t>(i ? 4 : 3));
        put16(p, 14, 0xffff); put16(p, 16, 0x1234); put16(p, 18, 0xfffe);
        put16(p, 20, static_cast<std::uint16_t>(i ? 32767 : -12345));
        put16(p, 22, static_cast<std::uint16_t>(i ? -1 : 23456));
        put16(p, 24, static_cast<std::uint16_t>(i ? 0 : -32768)); p[26] = 0x39;
        f.directory[i] = {ptr(p), i};
        const W g = 0x14c + i*0xd4;
        f.object[(g+0x0c)/4] = ptr(&f.position[i]); f.object[(g+0x10)/4] = 16;
        f.object[(g+0x14)/4] = ptr(&f.normals[i]); f.object[(g+0x18)/4] = 4;
        f.object[(g+0x2c)/4] = ptr(&f.uv0[i]); f.object[(g+0x30)/4] = 8;
        f.object[(g+0x34)/4] = ptr(&f.uv1[i]); f.object[(g+0x38)/4] = 8;
        f.object[(g+0x64)/4] = ptr(&f.aux[i]); f.object[(g+0x68)/4] = 8;
    }
    const W group = bit(scenario, 13) ? 1u : 0u;
    if (bit(scenario, 9)) f.directory[group].face = bit(scenario, 7) ? 0xfff : 0x800;
    f.object[0x34/4] = bit(scenario, 10) ? ptr(f.external) : ptr(&f.object[0x7b0c/4]);
    f.object[0x13c/4] = ptr(f.directory); f.object[0x140/4] = 2;
    const auto before = f.object;
    put(const_cast<B*>(image), 0x7197c, bit(scenario, 12) ? 0x3a800001 : 0x3a800000);
    put(const_cast<B*>(image), 0x71980, 0x3c010204);
    put(const_cast<B*>(image), 0x71984, bit(scenario, 12) ? 0x7fc12345 : 0x38000100);
    const W ordinal = bit(scenario, 8) ? (bit(scenario, 9) ? 0xffffffffu : 2u) : group;
    const FpuImage initial = {0x007f, 0x0120, 0xffff, {}, {}};
    FpuImage after{};
    using Face = W(__fastcall*)(void*, W, W);
    const auto call = reinterpret_cast<Face>(image + 0x10910);
    __asm { frstor [initial] }
    const W eax = call(f.object.data(), ordinal, face_flags(scenario));
    __asm { fnsave [after] }
    reply.eax = normalize(eax, f); reply.status = after.status & 0xffff; reply.tags = after.tags & 0xffff;
    std::memcpy(reply.registers, after.registers, sizeof(reply.registers));
    for (W i = 0; i < f.object.size(); ++i) {
        const W offset = i*4;
        if (offset < 0x88) {
            const bool pointer = offset == 0x18 || offset == 0x1c || offset == 0x20 || offset == 0x34 || offset == 0x80 || offset == 0x84;
            reply.low[i] = pointer ? normalize(f.object[i], f) : f.object[i];
        } else if (offset >= 0x7a00) {
            reply.high[(offset-0x7a00)/4] = f.object[i];
        } else check(f.object[i] == before[i]);
    }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--face-stdio") != 0) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xaf, 0x87, 0xd1, 0xb2, 0xe7, 0x28, 0xa0, 0xbe, 0x73, 0xc5, 0x2b, 0xe3, 0xb4, 0x4c, 0xc1, 0x96,
        0xab, 0x46, 0xda, 0x77, 0x99, 0xf2, 0x5a, 0x15, 0xd4, 0x0f, 0x8c, 0x9b, 0x0b, 0x42, 0x5e, 0xad,
    };
    std::vector<wchar_t> path;
    const HANDLE lock = open_gog_image(argv[1], 499712, sha, path);
    if (!lock) return 3;
    const auto image = reinterpret_cast<const B*>(LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH));
    CloseHandle(lock);
    if (!image) return 4;
    _setmode(_fileno(stdin), _O_BINARY); _setmode(_fileno(stdout), _O_BINARY);
    for (;;) {
        W scenario;
        const auto count = std::fread(&scenario, 1, sizeof(scenario), stdin);
        if (!count && std::feof(stdin)) return 0;
        if (count != sizeof(scenario) || scenario >= (1u << 14)) return 5;
        FaceReply reply{};
        if (!face(image, scenario, reply) || std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 6;
    }
}
