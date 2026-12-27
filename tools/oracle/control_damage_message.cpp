// SHA-checked Control.dll +0xe980 selector 0xb4. The receiver records its call.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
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
static bool local_selectors;
static bool target_selector;
static bool amount_selector;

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

Word __fastcall notify_target(Receiver* self, Word value) {
    auto& event = *self->event;
    ++event[0];
    event[1] = value;
    event[2] = (*self->owner)[0x54c / 4];
    event[3] = self->touch;
    if (self->touch) {
        Word converted;
        __asm {
            lea eax, value
            fld dword ptr [eax]
            fstp dword ptr [converted]
        }
        event[4] = converted;
    }
    (*self->owner)[0x54c / 4] ^= 0xa5a5a5a5;
    return 0xdeadbeef;
}

bool compare(BYTE* control, const Request& input, Response& output) {
    uint16_t cw;
    std::memcpy(&cw, input.fp.data(), sizeof(cw));
    if (cw != 0x007f || input.owner[0x560 / 4] > output.rows.size() ||
        (amount_selector && !(input.owner[0x618 / 4] & 0xff)) ||
        (!local_selectors && input.kind > 6) ||
        (local_selectors && (input.notify > 6 || input.kind == 0x31 ||
            input.kind == 0x7f || input.kind == 0xb4))) return false;
    output.owner = input.owner;
    output.rows = input.rows;
    output.owner[0x55c / 4] = reinterpret_cast<Word>(output.rows.data());
    std::array<Word, 7> table{};
    table[5] = reinterpret_cast<Word>(&notify);
    table[6] = reinterpret_cast<Word>(&notify_target);
    Receiver receiver{table.data(), &output.owner, &output.event, input.touch};
    output.owner[0x34 / 4] = target_selector && input.notify ? reinterpret_cast<Word>(&receiver) : 0;
    output.owner[0x38 / 4] = !local_selectors && !target_selector && input.notify ? reinterpret_cast<Word>(&receiver) : 0;
    Word external = input.input;
    Word* argument = &external;
    const Word alias = local_selectors ? input.notify : input.kind;
    if (target_selector) {
        switch (alias) {
        case 1: argument = &output.owner[0x54c / 4]; break;
        case 2: argument = &output.owner[0x50 / 4]; break;
        case 3: argument = &output.rows[0][2]; break;
        case 4: argument = &output.owner[0x660 / 4]; break;
        case 5: argument = &output.owner[0x5b0 / 4]; break;
        case 6: argument = &output.owner[0x1d4 / 4]; break;
        }
    } else if (local_selectors) {
        switch (alias) {
        case 1: argument = &output.owner[0x50 / 4]; break;
        case 2: argument = &output.owner[0x5b0 / 4]; break;
        case 3: argument = &output.owner[0x65c / 4]; break;
        case 4: argument = &output.owner[0x1d4 / 4]; break;
        case 5: argument = &output.rows[0][2]; break;
        case 6: argument = &output.rows[1][3]; break;
        }
    } else {
        switch (alias) {
        case 1: argument = &output.owner[0x660 / 4]; break;
        case 2: argument = &output.owner[0x590 / 4]; break;
        case 3: argument = &output.rows[0][2]; break;
        case 4: argument = &output.rows[1][3]; break;
        case 5: argument = &output.owner[0x58c / 4]; break;
        case 6: argument = &output.owner[0x594 / 4]; break;
        }
    }
    alignas(16) BYTE saved[512];
    const BYTE* initial = input.fp.data();
    BYTE* final = output.fp.data();
    Word* owner = output.owner.data();
    const BYTE* entry = control + 0xe980;
    const Word selector = amount_selector ? 0x31 : (target_selector ? 0x7f : (local_selectors ? input.kind : 0xb4));
    Word result = 0;
    __asm {
        fxsave saved
        mov eax, initial
        frstor [eax]
        push argument
        push selector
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
    output.owner[0x34 / 4] = input.owner[0x34 / 4];
    output.owner[0x38 / 4] = input.owner[0x38 / 4];
    output.owner[0x55c / 4] = input.owner[0x55c / 4];
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || (std::wcscmp(argv[2], L"--local") != 0 &&
        std::wcscmp(argv[2], L"--notify-7f") != 0 &&
        std::wcscmp(argv[2], L"--amount-31") != 0))) return 2;
    local_selectors = argc == 3 && std::wcscmp(argv[2], L"--local") == 0;
    target_selector = argc == 3 && std::wcscmp(argv[2], L"--notify-7f") == 0;
    amount_selector = argc == 3 && std::wcscmp(argv[2], L"--amount-31") == 0;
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
