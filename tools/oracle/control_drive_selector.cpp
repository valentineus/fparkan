// Control.dll RVA 0x51c0. Physical records, queue, graph and x87 boundary.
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
using Words = std::array<Word, 39>;
using Member = std::array<Word, 4>;
using Members = std::array<Member, 4>;
using Reference = std::array<Word, 23>;
using Records = std::array<Words, 6>;
using Rows = std::array<Word, 8>;
using Bytes = std::array<BYTE, 8>;
using QueueWords = std::array<Word, 32>;
struct Fp {
    Word control, status, tags, mxcsr;
    std::array<BYTE, 80> st;
};
struct Request {
    Word count, groups, current, action, reference_count, active_alias;
    Word length, capacity, reserved, eax;
    Words active;
    Records records;
    std::array<Members, 6> members;
    Words fallback;
    Members fallback_members;
    std::array<Reference, 4> references;
    std::array<Word, 6> velocity;
    std::array<Word, 36> incoming;
    Rows predecessors, distances;
    Bytes visited;
    QueueWords queue;
    Fp fp;
};
struct Response {
    Word length, capacity, allocated, changed, reserved, defined, unchanged, disabled_eax;
    Records records;
    Words fallback;
    Rows predecessors, distances;
    Bytes visited;
    QueueWords queue;
    Fp fp;
};
struct Record {
    Words words;
    const Members* members;
};
struct Graph {
    Word* predecessors;
    Word count, contacts;
    Record* records;
    const Word* incoming;
    Word* distances;
    BYTE* visited;
};
static_assert(sizeof(void*) == 4 && sizeof(Record) == 0xa0 && sizeof(Graph) == 0x1c);
static_assert(offsetof(Graph, incoming) == 0x10 && offsetof(Graph, visited) == 0x18);
static_assert(sizeof(Request) == 2568 && offsetof(Request, fp) == 2472);
static_assert(sizeof(Response) == 1420 && offsetof(Response, fp) == 1324);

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
    if (input.count > 6 || input.groups > 8 || input.reference_count > 4 ||
        input.length > input.capacity || input.capacity > 24 ||
        (input.active_alias != UINT32_MAX && input.active_alias >= input.count) ||
        input.fp.control != 0x007f || input.fp.status > 0xffff || input.fp.tags > 0xffff ||
        (input.fp.mxcsr & ~0x0000ffbf) != 0) return false;
    // +19d0 indexes the destination row. Additional fallback candidates must
    // be disabled when there is a nonempty graph.
    if (input.groups && input.count && (input.current >= input.count ||
        (input.groups > input.count && (input.fallback[1] & 1)))) return false;
    if (input.active_alias == UINT32_MAX && input.reference_count) return false;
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
    auto members = input.members;
    auto fallback_members = input.fallback_members;
    auto references = input.references;
    auto incoming = input.incoming;
    auto predecessors = input.predecessors;
    auto distances = input.distances;
    auto visited = input.visited;
    std::array<Record, 6> records{};
    for (size_t i = 0; i < records.size(); ++i) records[i] = {input.records[i], &members[i]};
    Record fallback{input.fallback, &fallback_members};
    Record active{input.active, input.active_alias == UINT32_MAX ? nullptr : &members[input.active_alias]};
    Graph graph{predecessors.data(), input.count, 0, records.data(), incoming.data(),
                distances.data(), visited.data()};
    const auto graph_before = graph;
    const auto active_before = active;
    alignas(4) std::array<BYTE, 0x44c> owner{};
    put(owner.data(), 0xc4, references.data());
    put(owner.data(), 0xc8, input.reference_count);
    put(owner.data(), 0xfc, input.current);
    put(owner.data(), 0x100, active);
    put(owner.data(), 0x1ac, input.action);
    put(owner.data(), 0x1c8, input.velocity);
    put(owner.data(), 0x368, input.reserved);
    put(owner.data(), 0x36c, queue);
    put(owner.data(), 0x370, input.length);
    put(owner.data(), 0x374, input.capacity);
    put(owner.data(), 0x388, input.groups);
    put(owner.data(), 0x390, graph);
    put(owner.data(), 0x3ac, fallback);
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
    BYTE* owner_ptr = owner.data();
    BYTE* entry = control + 0x51c0;
    const Word initial_eax = input.eax;
    Word result_eax, result_mxcsr;
    __asm {
        mov eax, fp_image
        frstor [eax]
        ldmxcsr dword ptr [mxcsr]
        mov ecx, owner_ptr
        mov eax, initial_eax
        call dword ptr [entry]
        mov result_eax, eax
        mov eax, fp_image
        fnsave [eax]
        stmxcsr dword ptr [result_mxcsr]
        fxrstor saved
    }
    queue = get<Word*>(owner.data(), 0x36c);
    out.length = get<Word>(owner.data(), 0x370);
    out.capacity = get<Word>(owner.data(), 0x374);
    out.allocated = queue != nullptr;
    out.changed = out.capacity != input.capacity;
    out.reserved = get<Word>(owner.data(), 0x368);
    out.defined = out.changed ? (std::max)(input.length, out.length) : out.capacity;
    out.disabled_eax = (input.active[1] & 1) ? 0 : result_eax;
    const Graph after = get<Graph>(owner.data(), 0x390);
    const Record active_after = get<Record>(owner.data(), 0x100);
    fallback = get<Record>(owner.data(), 0x3ac);
    out.unchanged = get<Word>(owner.data(), 0xfc) == input.current &&
        get<Word>(owner.data(), 0xc8) == input.reference_count &&
        get<Word>(owner.data(), 0x1ac) == input.action && get<Word>(owner.data(), 0x388) == input.groups &&
        get<decltype(input.velocity)>(owner.data(), 0x1c8) == input.velocity &&
        active_after.words == active_before.words && active_after.members == active_before.members &&
        fallback.members == &fallback_members && members == input.members &&
        fallback_members == input.fallback_members && references == input.references && incoming == input.incoming &&
        after.predecessors == graph_before.predecessors && after.count == graph_before.count &&
        after.contacts == graph_before.contacts && after.records == graph_before.records &&
        after.incoming == graph_before.incoming && after.distances == graph_before.distances &&
        after.visited == graph_before.visited && sentinel == get<Word>(control, 0x3b194);
    if (out.defined > out.queue.size() || (out.defined && !queue)) {
        if (queue) release(queue);
        return false;
    }
    if (out.defined) std::memcpy(out.queue.data(), queue, out.defined * sizeof(Word));
    if (queue) release(queue);
    for (size_t i = 0; i < records.size(); ++i) {
        if (records[i].members != &members[i]) out.unchanged = 0;
        out.records[i] = records[i].words;
    }
    out.fallback = fallback.words;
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
