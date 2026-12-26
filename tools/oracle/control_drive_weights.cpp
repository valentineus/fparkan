// Control.dll RVA 0x1790. The fixture owns all backing storage.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using State = std::array<Word, 39>;
using Record = std::array<Word, 40>;
using Matrix = std::array<Word, 16>;

struct Fp {
    Word control, status, tags, mxcsr;
    std::array<BYTE, 80> st;
};
struct Request {
    Word count;
    std::array<State, 4> states;
    Matrix authored, initial;
    Fp fp;
};
struct Response {
    Matrix weights;
    Word input_unchanged;
    Fp fp;
};
struct Graph {
    Word* predecessor;
    Word count, contacts;
    Record* records;
    Word* weights;
    Word* distance;
    BYTE* selected;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fp) == 96 && sizeof(Request) == 852 && sizeof(Response) == 164);
static_assert(offsetof(Request, fp) == 756 && offsetof(Response, fp) == 68);
static_assert(offsetof(Graph, count) == 4 && offsetof(Graph, records) == 12 &&
              offsetof(Graph, weights) == 16);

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

bool run(BYTE* control, const Request& input, Response& output) {
    if (input.count > 4 || input.fp.control != 0x007f || input.fp.status > 0xffff ||
        input.fp.tags > 0xffff || (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    std::array<Record, 4> records{};
    for (size_t i = 0; i < records.size(); ++i)
        std::memcpy(records[i].data(), input.states[i].data(), sizeof(State));
    const auto before = records;
    auto authored = input.authored;
    auto weights = input.initial;
    Graph graph{nullptr, input.count, 0, records.data(), weights.data(), nullptr, nullptr};
    const auto graph_before = graph;
    const std::array<Word, 3> constants{get<Word>(control, 0x3b188),
        get<Word>(control, 0x3b18c), get<Word>(control, 0x3b190)};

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
    using Prepare = void (__thiscall*)(Graph*, const Word*);
    reinterpret_cast<Prepare>(control + 0x1790)(&graph, authored.data());
    Word result_mxcsr;
    __asm {
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [result_mxcsr]
        fxrstor saved
    }
    output.weights = weights;
    output.fp.control = get<uint16_t>(image, 0);
    output.fp.status = get<uint16_t>(image, 4);
    output.fp.tags = get<uint16_t>(image, 8);
    output.fp.mxcsr = result_mxcsr;
    std::memcpy(output.fp.st.data(), image + 28, output.fp.st.size());
    output.input_unchanged = records == before && authored == input.authored &&
        graph.predecessor == graph_before.predecessor && graph.count == graph_before.count &&
        graph.contacts == graph_before.contacts && graph.records == graph_before.records &&
        graph.weights == graph_before.weights && graph.distance == graph_before.distance &&
        graph.selected == graph_before.selected &&
        constants == std::array<Word, 3>{get<Word>(control, 0x3b188),
            get<Word>(control, 0x3b18c), get<Word>(control, 0x3b190)};
    return true;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto module = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request input{};
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response output{};
        if (!run(module, input, output)) return 6;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
}
