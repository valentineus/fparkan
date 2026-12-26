// Control.dll +0x1000. Each packet contains the physical state, velocity,
// authored contact members, reference records, and the incoming FP state.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Vector = std::array<Word, 3>;
using Record = std::array<BYTE, 0xa0>;
using Member = std::array<Word, 4>;
using Reference = std::array<BYTE, 0x5c>;
using Registers = std::array<BYTE, 80>;

struct Fp {
    Word control, status, tags, mxcsr;
    Registers st;
};
struct Request {
    Record record;
    Vector linear, angular;
    Word count, action;
    std::array<Member, 4> members;
    std::array<Reference, 4> references;
    Fp fp;
};
struct Response {
    Word returned, memory_unchanged;
    Fp fp;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fp) == 96 && sizeof(Request) == 720 && sizeof(Response) == 104);
static_assert(offsetof(Request, linear) == 160 && offsetof(Request, angular) == 172);
static_assert(offsetof(Request, count) == 184 && offsetof(Request, action) == 188);
static_assert(offsetof(Request, members) == 192 && offsetof(Request, references) == 256);
static_assert(offsetof(Request, fp) == 624);

template<class T>
void put(BYTE* p, size_t offset, const T& value) {
    std::memcpy(p + offset, &value, sizeof(value));
}

template<class T>
T get(const BYTE* p, size_t offset) {
    T value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}

bool compare(BYTE* control, const Request& input, Response& output) {
    if (input.count > input.references.size() || input.fp.control != 0x007f ||
        input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbfu) != 0) return false;

    alignas(4) Record record = input.record;
    alignas(4) auto linear = input.linear;
    alignas(4) auto angular = input.angular;
    alignas(4) auto members = input.members;
    alignas(4) auto references = input.references;
    // Only the fixture supplies addresses. A zero count uses null pointers.
    put(record.data(), 0x9c, input.count ? reinterpret_cast<Word>(members.data()) : Word{0});
    const auto record_before = record;
    const auto linear_before = linear;
    const auto angular_before = angular;
    const auto members_before = members;
    const auto references_before = references;

    alignas(16) BYTE saved[512];
    alignas(4) BYTE image[108]{};
    BYTE* fp_image = image;
    const Word mxcsr = input.fp.mxcsr;
    __asm {
        fxsave saved
        fninit
        mov eax, fp_image
        fnsave [eax]
    }
    put(image, 0, static_cast<uint16_t>(input.fp.control));
    put(image, 4, static_cast<uint16_t>(input.fp.status));
    put(image, 8, static_cast<uint16_t>(input.fp.tags));
    std::memcpy(image + 28, input.fp.st.data(), input.fp.st.size());
    __asm {
        mov eax, fp_image
        frstor [eax]
        ldmxcsr dword ptr [mxcsr]
    }
    using Select = Word (__thiscall *)(BYTE*, const Word*, const Word*, const void*, Word, Word);
    output.returned = reinterpret_cast<Select>(control + 0x1000)(
        record.data(), linear.data(), angular.data(),
        input.count ? references.data() : nullptr, input.count, input.action);
    Word result_mxcsr;
    __asm {
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [result_mxcsr]
        fxrstor saved
    }
    output.fp.control = get<uint16_t>(image, 0);
    output.fp.status = get<uint16_t>(image, 4);
    output.fp.tags = get<uint16_t>(image, 8);
    output.fp.mxcsr = result_mxcsr;
    std::memcpy(output.fp.st.data(), image + 28, output.fp.st.size());
    output.memory_unchanged = record == record_before && linear == linear_before &&
        angular == angular_before && members == members_before && references == references_before;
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
