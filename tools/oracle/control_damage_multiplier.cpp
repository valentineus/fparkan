// SHA-checked 32-bit Control.dll +0x9f90, with complete owner and row snapshots.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Fpu = std::array<BYTE, 108>;
using Owner = std::array<Word, 0x668 / 4>;
using Rows = std::array<std::array<Word, 11>, 3>;
struct Request { Word argument; Owner owner; Rows rows; Fpu fp; };
struct Response { Owner owner; Rows rows; Fpu fp; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 1884 && sizeof(Response) == 1880);

bool compare(BYTE* control, const Request& input, Response& output) {
    uint16_t cw;
    std::memcpy(&cw, input.fp.data(), sizeof(cw));
    if (cw != 0x007f || input.owner[0x560 / 4] > output.rows.size()) return false;
    output.owner = input.owner;
    output.rows = input.rows;
    output.owner[0x55c / 4] = reinterpret_cast<Word>(output.rows.data());
    alignas(16) BYTE saved[512];
    const BYTE* initial = input.fp.data();
    BYTE* final = output.fp.data();
    Word* receiver = output.owner.data();
    const BYTE* entry = control + 0x9f90;
    const Word argument = input.argument;
    __asm {
        fxsave saved
        mov eax, initial
        frstor [eax]
        push argument
        mov ecx, receiver
        call entry
        mov eax, final
        fnsave [eax]
        fxrstor saved
    }
    // Normalize the temporary row allocation pointer to the input token.
    output.owner[0x55c / 4] = input.owner[0x55c / 4];
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    if (!load_gog_animesh_image(argv[1])) return 3;
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!compare(control, input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
