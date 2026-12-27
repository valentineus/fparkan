// Native Control.dll 0xdc40. Fixed-size x86 requests on stdin.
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
struct Row { Word flags, maximum, value; };
struct Request {
    Word ordinal, selector, multiplier, product, output;
    std::array<Row, 2> rows;
    Fpu fp;
};
struct Response { Word result, output; Fpu fp; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 152 && sizeof(Response) == 116);

bool compare(BYTE* control, const Request& input, Response& output) {
    uint16_t control_word;
    std::memcpy(&control_word, input.fp.data(), sizeof(control_word));
    if ((input.selector >= 1 && input.selector <= 3 && input.ordinal >= 2) ||
        control_word != 0x007f) return false;
    std::array<Word, 0x668 / 4> owner{};
    std::array<std::array<Word, 0x2c / 4>, 2> rows{};
    std::array<std::array<Word, 2>, 2> descriptors{};
    for (size_t i = 0; i < rows.size(); ++i) {
        descriptors[i] = {input.rows[i].flags, input.rows[i].maximum};
        rows[i][0] = reinterpret_cast<Word>(descriptors[i].data());
        rows[i][0x14 / 4] = input.rows[i].value;
    }
    owner[0x55c / 4] = reinterpret_cast<Word>(rows.data());
    owner[0x660 / 4] = input.multiplier;
    owner[0x548 / 4] = input.product;
    output.output = input.output;
    alignas(16) BYTE saved[512];
    const BYTE* initial = input.fp.data();
    BYTE* final = output.fp.data();
    BYTE* receiver_address = reinterpret_cast<BYTE*>(owner.data()) + 4;
    const BYTE* entry = control + 0xdc40;
    const Word ordinal = input.ordinal, selector = input.selector;
    Word* destination = &output.output;
    Word result = 0;
    __asm {
        fxsave saved
        mov eax, initial
        frstor [eax]
        push destination
        push selector
        mov ecx, receiver_address
        mov edx, ordinal
        call entry
        movzx eax, al
        mov result, eax
        mov eax, final
        fnsave [eax]
        fxrstor saved
    }
    output.result = result;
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
