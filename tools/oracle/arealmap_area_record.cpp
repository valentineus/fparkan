// ArealMap.dll 0x7640, standalone x86 oracle.
// Packets contain the x87 image, guarded owner and next word, then record bytes.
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
using Owner = std::array<Word, 34>;
struct Request {
    Word size, control, status, tags;
    BYTE st[80];
    Owner owner;
    Word next;
};
struct Reply {
    Word eax, control, status, tags, next;
    Owner owner;
    BYTE st[80];
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 236 && sizeof(Reply) == 236);
static constexpr Word Payload = 0x100000;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word word(const BYTE* p) {
    Word value;
    std::memcpy(&value, p, sizeof(value));
    return value;
}
static Word normalize(Word value, const std::vector<BYTE>& payload) {
    const Word base = ptr(payload.data());
    if (value < base || value - base > payload.size()) std::abort();
    return Payload + (value - base);
}
static bool valid(const Request& p, const std::vector<BYTE>& bytes) {
    if (p.control != 0x7f || (p.status & 0xffff8080) || p.tags > 0xffff || bytes.size() < 56)
        return false;
    const Word n = word(bytes.data() + 0x30), polys = word(bytes.data() + 0x34);
    if (n > 4096 || polys > 4096) return false;
    size_t at = 56 + size_t(n) * 12 + (size_t(n) + size_t(polys) * 3) * 8;
    if (at > bytes.size()) return false;
    for (Word i = 0; i < n; ++i) {
        const BYTE* v = bytes.data() + 56 + i * 12;
        if ((word(v) & 0x7f800000) == 0x7f800000 ||
            (word(v + 4) & 0x7f800000) == 0x7f800000) return false;
    }
    for (Word i = 0; i < polys; ++i) {
        if (bytes.size() - at < 4) return false;
        const Word terms = word(bytes.data() + at);
        if (terms > (bytes.size() - at - 4) / 12) return false;
        at += 4 + size_t(terms) * 12;
    }
    return true;
}

static bool run(BYTE* image, const Request& p, std::vector<BYTE>& payload, Reply& out) {
    if (!valid(p, payload)) return false;
    Owner owner = p.owner;
    Word next = p.next;
    const Word owner_ptr = ptr(&owner[2]), payload_ptr = ptr(payload.data()), next_ptr = ptr(&next);
    void* entry = image + 0x7640;
    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = p.control;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, 80);
    Word result;
    __asm {
        frstor fp
        push next_ptr
        push payload_ptr
        mov ecx, owner_ptr
        call entry
        mov result, eax
        fnsave fp
        fldcw word ptr fp
    }
    out = {};
    out.eax = word(payload.data() + 0x30) <= 1 ? normalize(result, payload) : result;
    out.control = fp.ControlWord & 0xffff;
    out.status = fp.StatusWord & 0xffff;
    out.tags = fp.TagWord & 0xffff;
    out.next = normalize(next, payload);
    owner[3] = normalize(owner[3], payload);
    owner[5] = normalize(owner[5], payload);
    owner[6] = normalize(owner[6], payload);
    out.owner = owner;
    std::memcpy(out.st, fp.RegisterArea, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const std::array<BYTE, 32> sha = {
        0xa2, 0x5f, 0x92, 0x54, 0xeb, 0xb3, 0x39, 0xd7, 0x0e, 0x2e, 0x07, 0xc8, 0x12, 0x19, 0x50,
        0x19, 0x1e, 0x95, 0x84, 0xca, 0x08, 0x58, 0xd8, 0xe9, 0xc2, 0xe2, 0xb6, 0xc6, 0x71, 0xed, 0xf6, 0xea};
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 294912, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    while (true) {
        Request p;
        const size_t n = std::fread(&p, 1, sizeof(p), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(p) || p.size > 1024 * 1024) return 4;
        std::vector<BYTE> payload(p.size);
        if (std::fread(payload.data(), 1, payload.size(), stdin) != payload.size()) return 5;
        Reply out{};
        if (!run(image, p, payload, out)) return 6;
        if (std::fwrite(&out, 1, sizeof(out), stdout) != sizeof(out) ||
            std::fwrite(payload.data(), 1, payload.size(), stdout) != payload.size()) return 7;
    }
    if (std::fflush(stdout)) return 8;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
