// Control.dll RVA 0x4f50. Bounded queue, live graph and x87 boundary.
#include "gog_camera.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Rows = std::array<Word, 64>;
using Bytes = std::array<BYTE, 64>;
using QueueWords = std::array<Word, 128>;
using Matrix = std::array<Word, 53 * 53>;
struct Fp {
    Word control, status, tags, mxcsr;
    std::array<BYTE, 80> st;
};
struct Request {
    Word count, groups, destination, clear, current, length, capacity, reserved;
    Matrix incoming;
    Rows predecessors, distances;
    Bytes visited;
    QueueWords queue;
    Fp fp;
};
struct Response {
    Word length, capacity, allocated, changed, reserved, defined, unchanged;
    Rows predecessors, distances;
    Bytes visited;
    QueueWords queue;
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
static_assert(sizeof(void*) == 4 && sizeof(Fp) == 96 && sizeof(Graph) == 28);
static_assert(offsetof(Graph, incoming) == 0x10 && offsetof(Graph, visited) == 0x18);
static_assert(sizeof(Request) == 12452 && offsetof(Request, fp) == 12356);
static_assert(sizeof(Response) == 1212 && offsetof(Response, fp) == 1116);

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

bool run(BYTE* control, const Request& input, Response& out) {
    if (input.count > 53 || input.length > input.capacity || input.length > 64 ||
        input.capacity > 96 || input.fp.control != 0x007f || input.fp.status > 0xffff ||
        input.fp.tags > 0xffff || (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    const Word source = input.clear || !input.length ? input.current : input.queue[input.length - 1];
    if (input.groups && input.count && (input.destination >= input.count || source >= input.count)) return false;
    using Allocate = void* (__cdecl*)(size_t);
    using Release = void (__cdecl*)(void*);
    const auto allocate = reinterpret_cast<Allocate>(control + 0x32ded);
    const auto release = reinterpret_cast<Release>(control + 0x32de2);
    Word* queue = nullptr;
    if (input.capacity) {
        queue = static_cast<Word*>(allocate(input.capacity * sizeof(Word)));
        if (!queue) return false;
        std::memcpy(queue, input.queue.data(), input.capacity * sizeof(Word));
    }
    auto incoming = input.incoming;
    auto predecessors = input.predecessors;
    auto distances = input.distances;
    auto visited = input.visited;
    const Graph graph{predecessors.data(), input.count, 0, nullptr, incoming.data(),
                      distances.data(), visited.data()};
    alignas(4) std::array<BYTE, 0x3ac> owner{};
    put(owner.data(), 0xfc, input.current);
    put(owner.data(), 0x368, input.reserved);
    put(owner.data(), 0x36c, queue);
    put(owner.data(), 0x370, input.length);
    put(owner.data(), 0x374, input.capacity);
    put(owner.data(), 0x388, input.groups);
    put(owner.data(), 0x390, graph);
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
    using Build = void (__thiscall*)(BYTE*, Word, BYTE);
    reinterpret_cast<Build>(control + 0x4f50)(owner.data(), input.destination, static_cast<BYTE>(input.clear));
    Word result_mxcsr;
    __asm {
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [result_mxcsr]
        fxrstor saved
    }
    queue = get<Word*>(owner.data(), 0x36c);
    out.length = get<Word>(owner.data(), 0x370);
    out.capacity = get<Word>(owner.data(), 0x374);
    out.allocated = queue != nullptr;
    // A successful growth replaces the allocation. The CRT may reuse an
    // earlier address after several growths in one call.
    out.changed = out.capacity != input.capacity;
    out.reserved = get<Word>(owner.data(), 0x368);
    out.defined = out.changed ? (std::max)(input.length, out.length) : out.capacity;
    const Graph after = get<Graph>(owner.data(), 0x390);
    out.unchanged = get<Word>(owner.data(), 0xfc) == input.current &&
        get<Word>(owner.data(), 0x388) == input.groups && incoming == input.incoming &&
        after.predecessors == graph.predecessors && after.count == graph.count &&
        after.contacts == graph.contacts && after.records == graph.records &&
        after.incoming == graph.incoming && after.distances == graph.distances &&
        after.visited == graph.visited && sentinel == get<Word>(control, 0x3b194);
    if (out.defined > out.queue.size() || (out.defined && !queue)) {
        if (queue) release(queue);
        return false;
    }
    if (out.defined) std::memcpy(out.queue.data(), queue, out.defined * sizeof(Word));
    if (queue) release(queue);
    out.predecessors = predecessors;
    out.distances = distances;
    out.visited = visited;
    out.fp.control = get<uint16_t>(image, 0);
    out.fp.status = get<uint16_t>(image, 4);
    out.fp.tags = get<uint16_t>(image, 8);
    out.fp.mxcsr = result_mxcsr;
    std::memcpy(out.fp.st.data(), image + 28, out.fp.st.size());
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
