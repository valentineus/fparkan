// AniMesh.dll 0x56c0, with bounded nodes and separate endpoint arguments.
// Build from an x86 Native Tools prompt
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools/oracle/animesh_node_endpoints.cpp /Fo:target/oracle/animesh_node_endpoints.obj /Fe:target/oracle/animesh_node_endpoints.exe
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
using Setter = Word (__stdcall*)(void*, Word, const Word*, const Word*);
static_assert(sizeof(void*) == 4);

// Include the first node whose byte offset has a nonzero high word.
constexpr Word rows = 224;
struct Packet {
    Word index, endpoints[4];
    Half status, tags;
    Byte st[80], mesh[0x200], nodes[rows][0x130];
};
struct Response {
    Word marker;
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
    }
}

static bool run(const Packet& input, Response& response, Setter setter) {
    const bool empty = input.tags == 0xffff && (input.status & 0x3800) == 0;
    const bool live = input.tags == 0x3fff && (input.status & 0x3800) == 0x3800;
    const Half exponent = static_cast<Half>(read_word(input.st + 8) & 0x7fff);
    if (input.index >= rows || read_word(input.mesh + 0x1a8) ||
        (!empty && !live) || (live && (!exponent || exponent == 0x7fff || !(input.st[7] & 0x80))) ||
        (input.status & ~0x7f3fU)) return false;
    response.packet = input;
    auto& p = response.packet;
    const Word native_base = reinterpret_cast<Word>(p.nodes);
    write_word(p.mesh + 0x1a8, native_base);
    constexpr Half control = 0x007f;
    FpuImage initial{}, after{};
    std::memcpy(initial.bytes, &control, 2);
    std::memcpy(initial.bytes + 4, &input.status, 2);
    std::memcpy(initial.bytes + 8, &input.tags, 2);
    std::memcpy(initial.bytes + 28, input.st, 80);
    restore_fpu(initial);
    const Word eax = setter(p.mesh, input.index, input.endpoints, input.endpoints + 2);
    save_fpu(after);
    Half control_after, status, tags;
    std::memcpy(&control_after, after.bytes, 2);
    std::memcpy(&status, after.bytes + 4, 2);
    std::memcpy(&tags, after.bytes + 8, 2);
    if (read_word(p.mesh + 0x1a8) != native_base || control_after != control ||
        std::memcmp(input.endpoints, p.endpoints, sizeof(input.endpoints))) return false;
    write_word(p.mesh + 0x1a8, 0);
    response.marker = eax;
    p.status = status;
    p.tags = tags;
    std::memcpy(p.st, after.bytes + 28, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const HMODULE image = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,
        0x8f,0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!image) return 2;
    const auto setter = reinterpret_cast<Setter>(reinterpret_cast<Byte*>(image) + 0x56c0);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    for (;;) {
        Packet input;
        const size_t length = std::fread(&input, 1, sizeof(input), stdin);
        if (!length) return std::ferror(stdin) ? 4 : std::fflush(stdout) ? 5 : 0;
        if (length != sizeof(input)) return 6;
        Response response;
        if (!run(input, response, setter)) return 7;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 8;
    }
}
