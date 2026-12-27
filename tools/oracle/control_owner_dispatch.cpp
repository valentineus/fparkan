// SHA-checked x86 fixture for Control +0x77f0 and its local +0x76f0 target.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
struct Request { Word selector, field, initial, outer, status, write, value, fp; };
struct Response {
    Word status, output, seen, selector, initial;
    std::array<BYTE, 86> fp;
    std::array<BYTE, 2> reserved;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 32 && sizeof(Response) == 108);
struct Context {
    const Request* input;
    void* receiver;
    Word seen, selector, initial;
    bool valid;
};
static Context* active;

static Word __fastcall outer_query(void* receiver, Word selector, Word* output) {
    if (receiver != active->receiver) active->valid = false;
    ++active->seen;
    active->selector = selector;
    active->initial = *output;
    if (active->input->write) *output = active->input->value;
    const Word fp = active->input->fp;
    __asm { fld dword ptr [fp] }
    return active->input->status;
}

static bool local_pointer_result(Word selector) {
    return selector == 0 || selector == 0xa || selector == 0x16 ||
        selector == 0x26 || selector == 0x202 || selector == 0x204;
}

static bool run(BYTE* image, const Request& input, Response& result) {
    if (input.outer > 1 || input.write > 1) return false;
    alignas(16) std::array<Word, 0x50 / 4> owner;
    owner.fill(0xa5a5a5a5);
    const void* local_table[] = {image + 0x76f0};
    const void* outer_table[] = {reinterpret_cast<void*>(outer_query)};
    const void** outer = outer_table;
    owner[0x14 / 4] = reinterpret_cast<Word>(local_table);
    owner[0x18 / 4] = input.outer ? reinterpret_cast<Word>(&outer) : 0;
    owner[0x4c / 4] = input.field;
    const auto before = owner;
    Context context{&input, &outer, 0, 0, 0, true};
    active = &context;
    Word output = input.initial, status = 0;
    const Word baseline = 0x3f800000;
    void* entry = image + 0x77f0;
    Word* receiver = owner.data();
    const Word selector = input.selector;
    Word* output_ptr = &output;
    alignas(16) BYTE host[512];
    std::array<BYTE, 108> initial{}, observed{};
    initial[0] = 0x7f;
    initial[8] = initial[9] = 0xff;
    for (unsigned i = 0; i < 80; ++i) initial[28 + i] = static_cast<BYTE>(i + 1);
    BYTE* fp_start = initial.data();
    BYTE* fp_end = observed.data();
    __asm {
        fxsave host
        mov eax, fp_start
        frstor [eax]
        fld dword ptr [baseline]
        push output_ptr
        mov ecx, receiver
        mov edx, selector
        call dword ptr [entry]
        mov status, eax
        mov eax, fp_end
        fnsave [eax]
        fxrstor host
    }
    if (!context.valid || owner != before || context.seen != input.outer) return false;
    if (!input.outer && local_pointer_result(input.selector)) {
        const auto start = reinterpret_cast<Word>(owner.data());
        if (output < start || output > start + 0x14) return false;
        output = 0x10000000 + (output - start);
    }
    result = {};
    result.status = status;
    result.output = output;
    result.seen = context.seen;
    result.selector = context.selector;
    result.initial = context.initial;
    // FNSAVE's pointer fields and reserved words are process-local.
    std::memcpy(result.fp.data(), observed.data(), 2);
    std::memcpy(result.fp.data() + 2, observed.data() + 4, 2);
    std::memcpy(result.fp.data() + 4, observed.data() + 8, 2);
    std::memcpy(result.fp.data() + 6, observed.data() + 28, 80);
    return true;
}

int wmain(int argc, wchar_t** argv) {
    constexpr std::array<BYTE, 32> sha = {
        0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,
        0xdc,0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e};
    if (argc != 2 || _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    HMODULE module = map_gog_image(argv[1], 299008, sha);
    if (!module) return 3;
    auto* image = reinterpret_cast<BYTE*>(module);
    Request input{};
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        Response result{};
        if (count != sizeof(input) || !run(image, input, result)) return 4;
        if (std::fwrite(&result, sizeof(result), 1, stdout) != 1) return 5;
    }
    FreeLibrary(module);
    return std::fflush(stdout) ? 6 : 0;
}
