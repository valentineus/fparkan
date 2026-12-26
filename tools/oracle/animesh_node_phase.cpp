// AniMesh.dll 0x5630 and 0x56a0. Bounded synthetic x86 calls, one packet per call.
// Build with MSVC x86 from the repository root
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_node_phase.cpp /Fo:target/oracle/animesh_node_phase.obj /Fe:target/oracle/animesh_node_phase.exe
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Half = std::uint16_t;
using Byte = unsigned char;
using Sample = Word (__fastcall*)(void*, Word, Word, Word);
using Metric = Word (__fastcall*)(void*, Word, Word);
static_assert(sizeof(void*) == 4, "x86 only");

constexpr Half control = 0x007f;
// 224 rows include the first index whose 0x130-byte offset has a high word.
constexpr Word rows = 224;
struct Packet {
    Word op, index, alpha, weight, base;
    Half status, tags;
    Byte st[80], mesh[0x200], nodes[rows][0x130];
};
struct Response {
    Word eax;
    Packet packet;
};
static_assert(sizeof(Packet) == 0x10c68 && sizeof(Response) == 0x10c6c);

static Word read_word(const Byte* p) {
    Word value;
    std::memcpy(&value, p, sizeof(value));
    return value;
}
static void write_word(Byte* p, Word value) {
    std::memcpy(p, &value, sizeof(value));
}
static Half read_half(const Byte* p) {
    Half value;
    std::memcpy(&value, p, sizeof(value));
    return value;
}
struct FpuImage { Byte bytes[108]; };
static void restore_fpu(const FpuImage& image) {
    const Byte* p = image.bytes;
    __asm {
        mov eax, p
        frstor [eax]
    }
}
static void save_fpu(FpuImage& image) {
    Byte* p = image.bytes;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
    }
}

// Only valid allocated node indices and well-formed x87 images are passed
// to the DLL. The packet's base is a normalized address for the metric EAX.
static bool run(const Packet& input, Response& response, Sample sample, Metric metric) {
    const bool empty = input.tags == 0xffff && (input.status & 0x3800) == 0;
    const bool live = input.tags == 0x3fff && (input.status & 0x3800) == 0x3800;
    const Half exponent = read_half(input.st + 8) & 0x7fff;
    if (input.op > 1 || input.index >= rows || read_word(input.mesh + 0x1a8) ||
        (!empty && !live) || (live && (!exponent || exponent == 0x7fff || !(input.st[7] & 0x80))) ||
        (input.status & ~0x7f3fU)) return false;
    response.packet = input;
    auto& p = response.packet;
    const Word native_base = reinterpret_cast<Word>(p.nodes);
    write_word(p.mesh + 0x1a8, native_base);
    FpuImage initial{}, after{};
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &input.status, 2);
    std::memcpy(initial.bytes + 8, &input.tags, 2);
    std::memcpy(initial.bytes + 28, input.st, 80);
    restore_fpu(initial);
    Word eax = input.op == 0 ? sample(p.mesh, input.index, input.alpha, input.weight)
                             : metric(p.mesh, input.index, input.alpha);
    save_fpu(after);
    if (input.op == 1) {
        if (eax != native_base) return false;
        eax = input.base;
    }
    if (read_word(p.mesh + 0x1a8) != native_base || read_half(after.bytes) != control) return false;
    write_word(p.mesh + 0x1a8, 0);
    response.eax = eax;
    p.status = read_half(after.bytes + 4);
    p.tags = read_half(after.bytes + 8);
    std::memcpy(p.st, after.bytes + 28, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const HMODULE image = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,
        0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!image) return 2;
    const auto* base = reinterpret_cast<Byte*>(image);
    const auto sample = reinterpret_cast<Sample>(base + 0x5630);
    const auto metric = reinterpret_cast<Metric>(base + 0x56a0);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    for (;;) {
        Packet input;
        const size_t length = std::fread(&input, 1, sizeof(input), stdin);
        if (!length) return std::ferror(stdin) ? 4 : std::fflush(stdout) ? 5 : 0;
        if (length != sizeof(input)) return 6;
        Response response;
        if (!run(input, response, sample, metric)) return 7;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 8;
    }
}
