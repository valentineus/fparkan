// Ngi32.dll 0x12010, standalone x86 resource-copy oracle.
// Run with the GOG Ngi32.dll path and --stdio. Packets contain a header,
// NRes bytes and a guarded destination. Replies contain x87 state and destination.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>
#include <vector>

using Word = std::uint32_t;
struct Request {
    Word mode, index, resource_size, destination_size, destination_offset;
    Word control, status, tags;
    BYTE st[80];
};
struct Reply {
    Word eax, control, status, tags;
    BYTE st[80];
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 112 && sizeof(Reply) == 96);
static BYTE* image;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word word(const BYTE* p) {
    Word value;
    std::memcpy(&value, p, sizeof(value));
    return value;
}
static Word& cell(Word rva) { return *reinterpret_cast<Word*>(image + rva); }

static bool run(const Request& p, const std::vector<BYTE>& resource,
                std::vector<std::uint64_t>& destination, Reply& reply) {
    if (p.mode > 3 || p.control != 0x7f || (p.status & 0xffff8080) || p.tags > 0xffff ||
        resource.size() < 16 || p.destination_offset >= p.destination_size ||
        word(resource.data()) != 0x7365524e || word(resource.data() + 12) != resource.size())
        return false;
    const Word count = word(resource.data() + 8);
    if (count > (resource.size() - 16) / 64) return false;
    const Word directory = p.resource_size - count * 64;
    if (static_cast<std::int32_t>(p.index) >= 0 && p.index < count) {
        const BYTE* row = resource.data() + directory + p.index * 64;
        const Word size = word(row + 0xc), offset = word(row + 0x38);
        // With count zero the native byte prologue must be skipped. Otherwise
        // its decrement wraps before the first length test.
        const Word address = ptr(destination.data()) + p.destination_offset;
        if ((!size && (address & ((p.mode & 1) ? 7u : 3u))) ||
            offset < 16 || offset > directory || size > directory - offset ||
            size > p.destination_size - p.destination_offset) return false;
    }
    Word lib[4] = {ptr(image + 0x318bc), count, ptr(resource.data()), ptr(resource.data() + directory)};
    void* dst = reinterpret_cast<BYTE*>(destination.data()) + p.destination_offset;
    cell(0x3a1b8) = ptr(image + ((p.mode & 1) ? 0x1e5d0 : 0x26070));
    cell(0x3a19c) = ptr(image + ((p.mode & 2) ? 0x24bb0 : 0x20120));
    const Word entry = *reinterpret_cast<const Word*>(lib[0] + 0x1c);
    if (entry != ptr(image + 0x12010)) return false;
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = p.control;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, 80);
    Word eax_value;
    // Preserve all eight x87 registers, including those marked empty.
    __asm {
        frstor fp
        push dst
        mov eax, p
        push dword ptr [eax + 4]
        lea eax, lib
        push eax
        call entry
        mov eax_value, eax
        fnsave fp
        fldcw word ptr fp
    }
    reply.eax = eax_value;
    reply.control = fp.ControlWord & 0xffff;
    reply.status = fp.StatusWord & 0xffff;
    reply.tags = fp.TagWord & 0xffff;
    std::memcpy(reply.st, fp.RegisterArea, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xba, 0xb9, 0x84, 0x0d, 0x94, 0xf4, 0xe4, 0xe7, 0x4f, 0xfc, 0x26, 0x67, 0x77, 0x24, 0xfa, 0x89,
        0x6c, 0xf4, 0x82, 0x38, 0x45, 0x50, 0x4d, 0x09, 0xa9, 0xe0, 0x25, 0xf8, 0x00, 0x16, 0xed, 0xf5};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 253952, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        Request p;
        const size_t n = std::fread(&p, 1, sizeof(p), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(p) || p.resource_size > 1024 * 1024 || p.destination_size > 1024 * 1024 ||
            !p.destination_size || p.destination_size % 8) return 4;
        std::vector<BYTE> resource(p.resource_size);
        std::vector<std::uint64_t> destination(p.destination_size / 8);
        if (std::fread(resource.data(), 1, resource.size(), stdin) != resource.size() ||
            std::fread(destination.data(), 1, p.destination_size, stdin) != p.destination_size) return 5;
        Reply reply{};
        if (!run(p, resource, destination, reply)) return 6;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply) ||
            std::fwrite(destination.data(), 1, p.destination_size, stdout) != p.destination_size) return 7;
    }
    if (std::fflush(stdout)) return 8;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
