// AniMesh.dll +0xbd50. The native allocator owns all backing blocks.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Row = std::array<Word, 4>;
using Rows = std::array<Row, 18>;
using Registers = std::array<BYTE, 80>;

struct Fp {
    Word control, status, tags, mxcsr;
    Registers st;
};
struct Request {
    Word table, length, capacity, present, steps;
    Rows rows;
    std::array<Word, 8> requested;
    Fp fp;
};
struct Step {
    Word table, length, capacity, present, changed;
    Rows rows;
    Fp fp;
};
struct Response { std::array<Step, 8> steps; };
struct Container {
    Word table;
    Row* rows;
    Word length, capacity;
};
static_assert(sizeof(void*) == 4 && sizeof(Container) == 16);
static_assert(sizeof(Fp) == 96 && sizeof(Request) == 436);
static_assert(sizeof(Step) == 404 && sizeof(Response) == 3232);
static_assert(offsetof(Request, rows) == 20 && offsetof(Request, requested) == 308);
static_assert(offsetof(Request, fp) == 340);

template<class T>
T get(const BYTE* p, size_t offset) {
    T value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
template<class T>
void put(BYTE* p, size_t offset, const T& value) {
    std::memcpy(p + offset, &value, sizeof(value));
}
Fp snapshot_fp() {
    alignas(4) BYTE image[108];
    BYTE* p = image;
    Word mxcsr;
    __asm {
        mov eax, p
        fnsave [eax]
        frstor [eax]
        stmxcsr dword ptr [mxcsr]
    }
    Fp fp{get<uint16_t>(image, 0), get<uint16_t>(image, 4), get<uint16_t>(image, 8), mxcsr, {}};
    std::memcpy(fp.st.data(), image + 28, fp.st.size());
    return fp;
}

bool compare(BYTE* mesh, const Request& input, Response& output) {
    if (input.capacity > input.rows.size() || input.length > input.capacity ||
        input.present > 1 || (input.capacity && !input.present) ||
        input.steps < 1 || input.steps > input.requested.size() ||
        input.fp.control != 0x007f || input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    for (Word i = 0; i < input.steps; ++i) if (input.requested[i] > 16) return false;
    using Allocate = void* (__cdecl *)(Word);
    using Release = void (__cdecl *)(void*);
    using Resize = void (__thiscall *)(Container*, Word);
    const auto allocate = reinterpret_cast<Allocate>(mesh + 0x19466);
    const auto release = reinterpret_cast<Release>(mesh + 0x1935d);
    Container container{input.table, nullptr, input.length, input.capacity};
    if (input.present) {
        container.rows = static_cast<Row*>(allocate(input.capacity * sizeof(Row)));
        if (!container.rows) return false;
        if (input.capacity) std::memcpy(container.rows, input.rows.data(), input.capacity * sizeof(Row));
    }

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
    for (Word i = 0; i < input.steps; ++i) {
        auto& step = output.steps[i];
        const Word old = reinterpret_cast<Word>(container.rows);
        reinterpret_cast<Resize>(mesh + 0xbd50)(&container, input.requested[i]);
        step.table = container.table;
        step.length = container.length;
        step.capacity = container.capacity;
        step.present = container.rows != nullptr;
        step.changed = reinterpret_cast<Word>(container.rows) != old;
        if (container.capacity > step.rows.size() || (container.capacity && !container.rows)) {
            __asm { fxrstor saved }
            if (container.rows) release(container.rows);
            return false;
        }
        if (container.capacity) std::memcpy(step.rows.data(), container.rows, container.capacity * sizeof(Row));
        step.fp = snapshot_fp();
    }
    __asm { fxrstor saved }
    if (container.rows) release(container.rows);
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    if (!mesh) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!compare(reinterpret_cast<BYTE*>(mesh), input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
