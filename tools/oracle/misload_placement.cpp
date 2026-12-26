// MisLoad.dll RVA 0x1d80. Build x86 with /std:c++20 /Od /EHsc /W4 /WX.
// Pass the GOG DLL and --stdio. Packets use little-endian words.
#include "gog_image.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Request = std::array<Word, 28>;
using Reply = std::array<Word, 38>;
static_assert(sizeof(void*) == 4);

static bool run(BYTE* image, const Request& q, Reply& out) {
    if (q[6] > 0x7f7f || q[7] > 0xffff) return false;
    FLOATING_SAVE_AREA fp{}, host{};
    fp.ControlWord = 0x007f;
    fp.StatusWord = q[6];
    fp.TagWord = q[7];
    std::memcpy(fp.RegisterArea, q.data() + 8, 80);
    std::array<Word, 16> matrix;
    matrix.fill(0xa5a5a5a5);
    const Word* position = q.data();
    const Word* orientation = q.data() + 3;
    Word* output = matrix.data();
    const Word entry = reinterpret_cast<Word>(image + 0x1d80);
    Word result;
    __asm {
        fnsave host
        frstor fp
        push orientation
        push position
        push output
        call entry
        add esp, 12
        mov result, eax
        fnsave fp
        frstor host
    }
    if (result != reinterpret_cast<Word>(output) || (fp.ControlWord & 0xffff) != 0x007f)
        return false;
    std::copy(matrix.begin(), matrix.end(), out.begin());
    out[16] = fp.StatusWord & 0xffff;
    out[17] = fp.TagWord & 0xffff;
    std::memcpy(out.data() + 18, fp.RegisterArea, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio") ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 2;
    const std::array<BYTE, 32> sha = {
        0xc6,0x07,0x76,0x2b,0xb6,0x7d,0xb1,0x4c,0xa5,0x30,0x92,0x7c,0x8e,0x13,0x47,0x33,
        0x9b,0x62,0xb0,0xa1,0x63,0xac,0x90,0xc7,0x08,0xee,0x83,0x14,0x22,0x92,0xe2,0xbf};
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 77824, sha));
    if (!image) return 3;
    for (;;) {
        Request q;
        const size_t n = std::fread(q.data(), 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) return std::fflush(stdout) ? 4 : 0;
        Reply out{};
        if (n != sizeof(q) || !run(image, q, out) ||
            std::fwrite(out.data(), 1, sizeof(out), stdout) != sizeof(out)) return 5;
    }
}
