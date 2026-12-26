// Control.dll RVA 0x19d0. A bounded live graph and its x87 boundary.
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Matrix = std::array<Word, 36>;
using Words = std::array<Word, 8>;
using Bytes = std::array<BYTE, 8>;

struct Fp {
    Word control, status, tags, mxcsr;
    std::array<BYTE, 80> st;
};
struct Request {
    Word count, source, destination;
    Matrix incoming;
    Words predecessors, distances;
    Bytes visited;
    Fp fp;
};
struct Response {
    Words predecessors, distances;
    Bytes visited;
    Word input_unchanged;
    Fp fp;
};
struct Graph {
    Word* predecessors;
    Word count, contacts;
    void* records;
    const Word* incoming;
    Word* distances;
    BYTE* visited;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fp) == 96 && sizeof(Request) == 324 && sizeof(Response) == 172);
static_assert(offsetof(Request, fp) == 228 && offsetof(Response, fp) == 76);
static_assert(offsetof(Graph, incoming) == 0x10 && offsetof(Graph, visited) == 0x18);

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
    if (input.count > 6 || (input.count && input.destination >= input.count) ||
        input.fp.control != 0x007f || input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    auto incoming = input.incoming;
    auto predecessors = input.predecessors;
    auto distances = input.distances;
    auto visited = input.visited;
    Graph graph{predecessors.data(), input.count, 0, nullptr, incoming.data(),
                distances.data(), visited.data()};
    const auto graph_before = graph;
    const Word sentinel = get<Word>(control, 0x3b194);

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
    using Solve = void (__thiscall*)(Graph*, Word, Word);
    reinterpret_cast<Solve>(control + 0x19d0)(&graph, input.source, input.destination);
    Word result_mxcsr;
    __asm {
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [result_mxcsr]
        fxrstor saved
    }
    output.predecessors = predecessors;
    output.distances = distances;
    output.visited = visited;
    output.input_unchanged = incoming == input.incoming &&
        graph.predecessors == graph_before.predecessors && graph.count == graph_before.count &&
        graph.contacts == graph_before.contacts && graph.records == graph_before.records &&
        graph.incoming == graph_before.incoming && graph.distances == graph_before.distances &&
        graph.visited == graph_before.visited && sentinel == get<Word>(control, 0x3b194);
    output.fp.control = get<uint16_t>(image, 0);
    output.fp.status = get<uint16_t>(image, 4);
    output.fp.tags = get<uint16_t>(image, 8);
    output.fp.mxcsr = result_mxcsr;
    std::memcpy(output.fp.st.data(), image + 28, output.fp.st.size());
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
