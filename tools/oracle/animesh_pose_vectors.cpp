// AniMesh.dll RVA 0x12c50, 0x12c80 and 0x13030, with raw overlapping operands.
// Build from an x86 Native Tools prompt
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_pose_vectors.cpp /Fo:target/oracle/animesh_pose_vectors.obj /Fe:target/oracle/animesh_pose_vectors.exe
#include "gog_animesh.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Half = std::uint16_t;
using Byte = unsigned char;
using Vector = Word (__fastcall*)(void*, const void*, const void*);
static_assert(sizeof(void*) == 4);

struct Packet {
    Word op, destination, left, right, eax_in, scale;
    Half control, status, tags, reserved;
    Byte st[80], memory[64];
};
struct Response { Word eax; Packet packet; };
struct FpuImage { Byte bytes[108]; };
static_assert(sizeof(Packet) == 176 && sizeof(Response) == 180);

static Half read_half(const Byte* p) { Half w; std::memcpy(&w, p, 2); return w; }
static void restore_fpu(const FpuImage& image) {
    const Byte* p = image.bytes;
    __asm { mov eax, p }
    __asm { frstor [eax] }
}
static void save_fpu(FpuImage& image) {
    Byte* p = image.bytes;
    __asm { mov eax, p }
    __asm { fnsave [eax] }
}
static Word initialize_scale(void* entry, Word eax_in) {
    Word eax_out;
    __asm {
        mov eax, eax_in
        call entry
        mov eax_out, eax
    }
    return eax_out;
}

static bool run(const Packet& input, Response& response, Byte* image) {
    if (input.op > 2 || (input.control != 0x007f && input.control != 0x027f && input.control != 0x037f) ||
        (input.tags != 0xffff && input.tags != 0x3fff) ||
        (input.status & ~0x7f3fU) || input.reserved ||
        (input.op < 2 && (input.destination > 52 || input.left > 52 || input.right > 52))) return false;
    response.packet = input;
    auto& p = response.packet;
    *reinterpret_cast<Word*>(image + 0x26c60) = p.scale;
    FpuImage initial{}, after{};
    std::memcpy(initial.bytes, &p.control, 2);
    std::memcpy(initial.bytes + 4, &p.status, 2);
    std::memcpy(initial.bytes + 8, &p.tags, 2);
    std::memcpy(initial.bytes + 28, p.st, 80);
    alignas(16) Byte host[512];
    __asm { fxsave host }
    restore_fpu(initial);
    Word eax;
    if (p.op == 2) {
        eax = initialize_scale(image + 0x13030, p.eax_in);
    } else {
        auto entry = reinterpret_cast<Vector>(image + (p.op == 0 ? 0x12c50 : 0x12c80));
        eax = entry(p.memory + p.destination, p.memory + p.left, p.memory + p.right);
    }
    save_fpu(after);
    __asm { fxrstor host }
    if (read_half(after.bytes) != p.control) return false;
    if (p.op < 2) {
        if (eax != reinterpret_cast<Word>(p.memory + p.destination)) return false;
        eax = p.destination;
    }
    response.eax = eax;
    p.status = read_half(after.bytes + 4);
    p.tags = read_half(after.bytes + 8);
    std::memcpy(p.st, after.bytes + 28, 80);
    p.scale = *reinterpret_cast<Word*>(image + 0x26c60);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    if (std::wcscmp(argv[2], L"--stdio")) return 1;
    auto* image = reinterpret_cast<Byte*>(map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e}));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    for (;;) {
        Packet input;
        const size_t size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size) return std::ferror(stdin) ? 4 : std::fflush(stdout) ? 5 : 0;
        if (size != sizeof(input)) return 6;
        Response response;
        if (!run(input, response, image)) return 7;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 8;
    }
}
