// SHA-checked Control.dll +0xe980 selector 0xb4. The receiver records its call.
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
using Event = std::array<Word, 6>;
struct Request { Word kind, input, notify, touch; Owner owner; Rows rows; Fpu fp; };
struct Response { Word result, input_after; Event event; Owner owner; Rows rows; Fpu fp; };
struct Receiver { Word* table; Owner* owner; Event* event; Word touch; };
static_assert(sizeof(void*) == 4 && sizeof(Request) == 1896 && sizeof(Response) == 1912);

void __fastcall notify(Receiver* self, Word selector, Word* value) {
    auto& event = *self->event;
    ++event[0];
    event[1] = selector;
    event[2] = *value;
    event[3] = (*self->owner)[0x660 / 4];
    event[4] = (*self->owner)[0x590 / 4];
    if (self->touch) {
        Word converted;
        __asm {
            mov eax, value
            fld dword ptr [eax]
            fstp dword ptr [converted]
        }
        event[5] = converted;
    }
    *value ^= 0xa5a5a5a5;
}

bool compare(BYTE* control, const Request& input, Response& output) {
    uint16_t cw;
    std::memcpy(&cw, input.fp.data(), sizeof(cw));
    if (cw != 0x007f || input.kind > 6 || input.owner[0x560 / 4] > output.rows.size()) return false;
    output.owner = input.owner;
    output.rows = input.rows;
    output.owner[0x55c / 4] = reinterpret_cast<Word>(output.rows.data());
    std::array<Word, 6> table{};
    table[5] = reinterpret_cast<Word>(&notify);
    Receiver receiver{table.data(), &output.owner, &output.event, input.touch};
    output.owner[0x38 / 4] = input.notify ? reinterpret_cast<Word>(&receiver) : 0;
    Word external = input.input;
    Word* argument = &external;
    switch (input.kind) {
    case 1: argument = &output.owner[0x660 / 4]; break;
    case 2: argument = &output.owner[0x590 / 4]; break;
    case 3: argument = &output.rows[0][2]; break;
    case 4: argument = &output.rows[1][3]; break;
    case 5: argument = &output.owner[0x58c / 4]; break;
    case 6: argument = &output.owner[0x594 / 4]; break;
    }
    alignas(16) BYTE saved[512];
    const BYTE* initial = input.fp.data();
    BYTE* final = output.fp.data();
    Word* owner = output.owner.data();
    const BYTE* entry = control + 0xe980;
    Word result = 0;
    __asm {
        fxsave saved
        mov eax, initial
        frstor [eax]
        push argument
        push 0xb4
        push owner
        call entry
        mov result, eax
        mov eax, final
        fnsave [eax]
        fxrstor saved
    }
    output.result = result;
    output.input_after = external;
    // Restore the two input tokens after using native pointers in the call.
    output.owner[0x38 / 4] = input.owner[0x38 / 4];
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
