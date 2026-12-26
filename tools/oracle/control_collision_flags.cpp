// Control.dll +0x1f670 on an object constructed by +0x1f290.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
constexpr size_t object_size = 0x68;

struct Request {
    Word initial, mask, scene, kind;
};

struct Response {
    Word returned, flags;
    std::array<BYTE, object_size> delta;
    Word children_unchanged, x87_unchanged, mxcsr_unchanged;
};

static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 16 && sizeof(Response) == 124);

Word word(const BYTE* p, size_t at) {
    Word value;
    std::memcpy(&value, p + at, sizeof(value));
    return value;
}

void put(BYTE* p, size_t at, Word value) {
    std::memcpy(p + at, &value, sizeof(value));
}

struct Child {
    const BYTE* pointer;
    size_t size;
    std::array<BYTE, 48> before{};
};

bool add_child(std::array<Child, 4>& children, size_t& count, Word pointer, size_t size) {
    if (!pointer || count == children.size() || size > children[0].before.size()) return false;
    auto& child = children[count++];
    child.pointer = reinterpret_cast<const BYTE*>(pointer);
    child.size = size;
    std::memcpy(child.before.data(), child.pointer, size);
    return true;
}

bool same_x87(const BYTE* a, const BYTE* b) {
    // FNSAVE's instruction/data addresses are not arithmetic state. Compare
    // the control, status, tag, and all eight 80-bit register payloads.
    return !std::memcmp(a, b, 2) && !std::memcmp(a + 4, b + 4, 2) &&
           !std::memcmp(a + 8, b + 8, 2) && !std::memcmp(a + 28, b + 28, 80);
}

bool compare(BYTE* control, const Request& input, Response& output) {
    if (input.kind != 0 && input.kind != 1 && input.kind != 3 &&
        input.kind != 4 && input.kind != 9) return false;

    alignas(4) std::array<BYTE, object_size> object;
    object.fill(0xa5);
    using Construct = BYTE* (__thiscall *)(BYTE*, Word, Word);
    using Destroy = void (__fastcall *)(BYTE*);
    using Publish = Word (__fastcall *)(BYTE*, Word);
    if (reinterpret_cast<Construct>(control + 0x1f290)(object.data(), input.scene, input.kind) != object.data() ||
        word(object.data(), 0) != reinterpret_cast<Word>(control + 0x3c2fc) ||
        word(object.data(), 4) != reinterpret_cast<Word>(control + 0x3c2f4) ||
        word(object.data(), 8) != input.scene || word(object.data(), 0x20) != input.kind ||
        word(object.data(), 0x30) != 0) return false;

    std::array<Child, 4> children{};
    size_t count = 0;
    if (input.kind == 3 || input.kind == 4) {
        if (!add_child(children, count, word(object.data(), 0x54), 0x1c)) return false;
    }
    if (input.kind == 4 || input.kind == 9) {
        const Word parent = word(object.data(), 0x64);
        if (!add_child(children, count, parent, 0x10)) return false;
        const auto* p = reinterpret_cast<const BYTE*>(parent);
        if (input.kind == 4) {
            if (!add_child(children, count, word(p, 4), 0x0c)) return false;
        } else {
            if (!add_child(children, count, word(p, 8), 0x30) ||
                !add_child(children, count, word(p, 0x0c), 0x10)) return false;
        }
    }
    put(object.data(), 0x30, input.initial);
    const auto before = object;

    // Seed two live finite x87 registers and non-default MXCSR flags.
    // Restore the host's complete FP state after the native call.
    alignas(16) BYTE saved[512];
    alignas(4) BYTE fp_before[108], fp_after[108];
    BYTE* before_fp = fp_before;
    BYTE* after_fp = fp_after;
    const uint16_t cw = 0x007f;
    const Word a = 0x3fc00000, b = 0xc0200000, initial_mxcsr = 0x1fa0;
    Word mxcsr_before, mxcsr_after;
    __asm {
        fxsave saved
        fninit
        fldcw word ptr [cw]
        fld dword ptr [a]
        fld dword ptr [b]
        ldmxcsr dword ptr [initial_mxcsr]
        stmxcsr dword ptr [mxcsr_before]
        mov eax, before_fp
        fnsave [eax]
        frstor [eax]
    }
    output.returned = reinterpret_cast<Publish>(control + 0x1f670)(object.data(), input.mask);
    __asm {
        mov eax, after_fp
        fnsave [eax]
        stmxcsr dword ptr [mxcsr_after]
        fxrstor saved
    }

    output.flags = word(object.data(), 0x30);
    for (size_t i = 0; i < object_size; ++i) output.delta[i] = before[i] ^ object[i];
    output.children_unchanged = 1;
    for (size_t i = 0; i < count; ++i) {
        const auto& child = children[i];
        if (std::memcmp(child.before.data(), child.pointer, child.size)) output.children_unchanged = 0;
    }
    output.x87_unchanged = same_x87(fp_before, fp_after);
    output.mxcsr_unchanged = mxcsr_before == mxcsr_after;
    reinterpret_cast<Destroy>(control + 0x1f470)(object.data());
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!mesh || !control) return 3;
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
