// AniMesh.dll 0x12880, with the normally loaded Ngi32 FastProc table.
// Build from an x86 Native Tools prompt
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_key_sample.cpp /Fo:target/oracle/animesh_key_sample.obj /Fe:target/oracle/animesh_key_sample.exe
#include "gog_animesh.h"
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Half = std::uint16_t;
using Byte = unsigned char;
using Sample = Word (__thiscall*)(void*, Word, Word*, Word*);
static_assert(sizeof(void*) == 4);

struct Author { Half words[19]; };
struct Key { Word position[3], frame; std::int16_t rotation[4]; };
struct Packet {
    Word node, time, frame_count, cell, mxcsr;
    Half status, tags;
    Byte st[80];
    Word quaternion[4], position[3];
    Author authors[3];
    Half map[24];
    Key keys[4];
};
struct Response { Word kind, value; Packet packet; };
static_assert(sizeof(Author) == 0x26 && sizeof(Key) == 0x18);
static_assert(offsetof(Packet, keys) == 296 && sizeof(Packet) == 392 && sizeof(Response) == 400);
struct FpuImage { Byte bytes[108]; };
static constexpr Half control = 0x007f;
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

static bool run(const Packet& input, Response& response, Sample sample, Byte* ngi) {
    if (input.node >= 3 || input.frame_count > 8 ||
        (input.tags != 0xffff && input.tags != 0x3fff) ||
        (input.status & ~0x7f3fU) || (input.mxcsr & ~0xffffU) ||
        (input.mxcsr & 0x1f80U) != 0x1f80U) return false;
    const auto& a = input.authors[input.node];
    if (a.words[3] >= 4 || (a.words[2] != 0xffff && a.words[2] + input.frame_count > 24)) return false;
    for (Word i = 0; i < 24; ++i) if (input.map[i] >= 4) return false;
    response.packet = input;
    auto& p = response.packet;
    alignas(16) Word node[0x130 / 4] = {}, model[0xa0 / 4] = {};
    node[8 / 4] = p.node;
    node[0x12c / 4] = reinterpret_cast<Word>(model);
    model[0] = reinterpret_cast<Word>(p.authors);
    model[0x18 / 4] = reinterpret_cast<Word>(p.keys);
    model[0x1c / 4] = reinterpret_cast<Word>(p.map);
    model[0x9c / 4] = p.frame_count;
    *reinterpret_cast<Word*>(ngi + 0x3722c) = p.cell;
    FpuImage initial{}, after{};
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &p.status, 2);
    std::memcpy(initial.bytes + 8, &p.tags, 2);
    std::memcpy(initial.bytes + 28, p.st, 80);
    alignas(16) Byte host[512];
    Word host_csr, csr = p.mxcsr;
    __asm { fxsave host }
    __asm { stmxcsr host_csr }
    __asm { ldmxcsr csr }
    restore_fpu(initial);
    const Word eax = sample(node, p.time, p.quaternion, p.position);
    save_fpu(after);
    __asm { stmxcsr csr }
    __asm { fxrstor host }
    __asm { ldmxcsr host_csr }
    p.mxcsr = csr;
    p.status = read_half(after.bytes + 4);
    p.tags = read_half(after.bytes + 8);
    std::memcpy(p.st, after.bytes + 28, 80);
    p.cell = *reinterpret_cast<Word*>(ngi + 0x3722c);
    if (eax == reinterpret_cast<Word>(p.quaternion)) { response.kind = 0; response.value = 0; }
    else if (eax == reinterpret_cast<Word>(p.position)) { response.kind = 1; response.value = 0; }
    else { response.kind = 2; response.value = eax; }
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 3 && argc != 4) || std::wcscmp(argv[2], L"--stdio")) return 1;
    auto* image = reinterpret_cast<Byte*>(load_gog_animesh_image(argv[1]));
    auto* ngi = reinterpret_cast<Byte*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 2;
    const auto fast = *reinterpret_cast<void***>(image + 0x200f4);
    if (!fast || fast[0x44 / 4] != ngi + 0x15d80) return 3;
    auto& scale = *reinterpret_cast<Word*>(image + 0x26c60);
    if (scale != 0x38000100) return 3;
    if (argc == 4) {
        if (!std::wcscmp(argv[3], L"7f7fffff")) scale = 0x7f7fffff;
        else if (!std::wcscmp(argv[3], L"00000001")) scale = 0x00000001;
        else return 1;
    }
    const auto sample = reinterpret_cast<Sample>(image + 0x12880);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    for (;;) {
        Packet input;
        const size_t size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size) return std::ferror(stdin) ? 5 : std::fflush(stdout) ? 6 : 0;
        if (size != sizeof(input)) return 7;
        Response response;
        if (!run(input, response, sample, ngi)) return 8;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 9;
    }
}
