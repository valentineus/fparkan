// AniMesh.dll RVA 0x6e50. This entry only computes addresses. The synthetic
// ECX value is never dereferenced, including for the null-owner cases.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
using Request = std::array<Word, 5>;
using Reply = std::array<Word, 4>;
using Query = Word (__fastcall*)(void*, Word, Word*);

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    const HMODULE module = map_gog_image(argv[1], 172032, {
        0x65,0x65,0x9b,0xf6,0x7f,0x20,0xe5,0xbe,0x77,0xd6,0x7a,0x5b,0x2f,0x59,0x96,0x8f,
        0x61,0xb9,0x42,0x93,0x14,0x38,0x07,0xfa,0x59,0xca,0x45,0x1c,0x56,0x0c,0x4f,0x7e});
    if (!module) return 3;
    const auto query = reinterpret_cast<Query>(reinterpret_cast<BYTE*>(module) + 0x6e50);
    for (;;) {
        Request q;
        const size_t n = std::fread(q.data(), 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        if (n != sizeof(q)) return 5;
        std::array<Word, 3> guarded{q[3], q[2], q[4]};
        const Word result = query(reinterpret_cast<void*>(q[1]), q[0], &guarded[1]);
        const Reply reply{result, guarded[1], guarded[0], guarded[2]};
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 5;
    }
}
