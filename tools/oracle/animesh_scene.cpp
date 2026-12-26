// AniMesh.dll scene matrix getter 0x2470 and mesh notifications.
// Build from the repository root in an x86 Native Tools prompt.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_scene.cpp /Fo:target\tmp\animesh-scene.obj /Fe:target\tmp\animesh-scene.exe
// target\tmp\animesh-scene.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll"

#include "gog_animesh.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Matrix = std::array<Word, 16>;
using Getter = void (__stdcall*)(void*, Word, Word**);
using Notify = void (__stdcall*)(void*, void*, Word);
using Invalidate = void (__stdcall*)(void*);

constexpr Word local = 0x6f8 / 4, relative = 0x738 / 4, world = 0x778 / 4;
constexpr Word flags = 0x7b8 / 4, one = 0x3f800000;
constexpr Matrix matrix_local{one,0,0,0x41080000, 0,0,one,0xc0a80000, 0,0xbf800000,0,0x40100000, 0,0,0,one};
constexpr Matrix matrix_relative{0,one,0,0x40c00000, 0xbf800000,0,0,0x40800000, 0,0,one,0x3f400000, 0,0,0,one};
constexpr Matrix matrix_world{one,0,0,0x41800000, 0,one,0,0x41200000, 0,0,one,0x3fa00000, 0,0,0,one};
constexpr Matrix matrix_parent{0,0,one,0xc1000000, 0,one,0,0x3f800000, 0xbf800000,0,0,0x40200000, 0,0,0,one};

struct GetterCase {
    const char* label;
    Word selector, parent, joint, ready, repetitions;
    bool change_local{};
    Word source_slot{};
};

struct Scene {
    std::array<Word, 0x7bc / 4> words{};
    Matrix parent{matrix_parent};
    void** parent_table{};
    void** provider_table{};
    Word* output{};
    Word calls{}, query_selector{}, query_joint{}, output_at_query{};
    bool change_local{};
    Word source_slot{};
};

static Scene* active;
alignas(16) static unsigned char host[512], result[512];
static unsigned char fp[108];
static unsigned short cw = 0x007f;
static Word csr = 0x1f80;

static void begin_capture() {
    __asm {
        fxsave host
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw cw
        ldmxcsr csr
    }
}

static Word end_capture() {
    __asm {
        fxsave result
        fnsave fp
        fxrstor host
    }
    Word mxcsr;
    std::memcpy(&mxcsr, result + 24, sizeof(mxcsr));
    return mxcsr;
}

static void print_stack() {
    for (unsigned i = 28; i < sizeof(fp); ++i) std::printf("%02x", unsigned(fp[i]));
    std::puts("");
}

static Word normalized(const Scene& scene, const Word* address) {
    if (address == scene.words.data() + local) return local * 4;
    if (address == scene.words.data() + relative) return relative * 4;
    if (address == scene.words.data() + world) return world * 4;
    return 0xffffffff;
}

static void provide(Word selector, Word joint, Word** destination) {
    auto& scene = *active;
    ++scene.calls;
    scene.query_selector = selector;
    scene.query_joint = joint;
    scene.output_at_query = normalized(scene, scene.output);
    if (scene.change_local) scene.words[local + 3] = 0xc1100000;
    *destination = scene.source_slot ? scene.words.data() + scene.source_slot / 4 : scene.parent.data();
}

static void __stdcall parent_matrix(void*, Word selector, Word** destination) {
    provide(selector, 0xffffffff, destination);
}

static void __stdcall parent_node(void*, Word joint, Word selector, Word** destination) {
    provide(selector, joint, destination);
}

struct GetterRequest {
    Word selector, parent, joint, ready, repetitions, change_local, source_slot;
    Matrix local_matrix, relative_matrix, world_matrix, parent_matrix;
};
struct GetterReply {
    Word output, calls, selector, joint, published, ready, mxcsr, status, tags;
    std::array<Word, 48> matrices;
    std::array<BYTE, 80> registers;
};
static_assert(sizeof(GetterRequest) == 284 && sizeof(GetterReply) == 308);

static GetterReply run_getter(Getter entry, const GetterRequest& input) {
    Scene scene{};
    std::memcpy(scene.words.data() + local, input.local_matrix.data(), sizeof(Matrix));
    std::memcpy(scene.words.data() + relative, input.relative_matrix.data(), sizeof(Matrix));
    std::memcpy(scene.words.data() + world, input.world_matrix.data(), sizeof(Matrix));
    scene.parent = input.parent_matrix;
    scene.words[flags] = input.ready;
    scene.words[0x0c / 4] = input.joint;
    scene.change_local = input.change_local != 0;
    scene.source_slot = input.source_slot;
    void* parent_table[9]{};
    parent_table[0x20 / 4] = reinterpret_cast<void*>(&parent_matrix);
    scene.parent_table = parent_table;
    void* provider_table[5]{};
    provider_table[0x10 / 4] = reinterpret_cast<void*>(&parent_node);
    scene.provider_table = provider_table;
    if (input.parent) scene.words[0x8 / 4] = reinterpret_cast<Word>(&scene.parent_table);
    scene.words[0x12c / 4] = reinterpret_cast<Word>(&scene.provider_table);
    scene.output = scene.words.data();
    active = &scene;
    auto* receiver = scene.words.data();
    auto** output = &scene.output;
    const Word selector = input.selector, repetitions = input.repetitions;
    begin_capture();
    for (Word i = 0; i < repetitions; ++i) entry(receiver, selector, output);
    const Word mxcsr = end_capture();
    active = nullptr;
    GetterReply reply{};
    reply.output = normalized(scene, scene.output);
    reply.calls = scene.calls;
    reply.selector = scene.query_selector;
    reply.joint = scene.query_joint;
    reply.published = scene.output_at_query;
    reply.ready = scene.words[flags];
    reply.mxcsr = mxcsr;
    std::memcpy(&reply.status, fp + 4, 2);
    std::memcpy(&reply.tags, fp + 8, 2);
    std::memcpy(reply.matrices.data(), scene.words.data() + local, sizeof(reply.matrices));
    std::memcpy(reply.registers.data(), fp + 28, reply.registers.size());
    return reply;
}

static void print_getter(Getter entry, const GetterCase& input) {
    const auto reply = run_getter(entry, {input.selector, input.parent, input.joint, input.ready,
        input.repetitions, Word(input.change_local), input.source_slot,
        matrix_local, matrix_relative, matrix_world, matrix_parent});
    std::printf("%s %08x %08x %08x %08x %08x %08x %08x %04x %04x\n",
        input.label, reply.output, reply.calls, reply.selector, reply.joint,
        reply.published, reply.ready, reply.mxcsr, reply.status, reply.tags);
    for (size_t i = 0; i < reply.matrices.size(); ++i)
        std::printf("%08x%c", reply.matrices[i], i + 1 == reply.matrices.size() ? '\n' : ' ');
    print_stack();
}

static int getter_batch(Getter entry) {
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    GetterRequest request;
    for (;;) {
        const auto n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        const auto slot = request.source_slot;
        if (n != sizeof(request) || request.parent > 1 || request.change_local > 1 ||
            !request.repetitions || request.repetitions > 3 ||
            (slot && slot != local * 4 && slot != relative * 4 && slot != world * 4)) return 5;
        const auto reply = run_getter(entry, request);
        if (std::fwrite(&reply, sizeof(reply), 1, stdout) != 1) return 6;
    }
    return std::fflush(stdout) == 0 ? 0 : 7;
}

struct Receiver {
    void** table;
    Word ordinal;
};

struct EventCase {
    const char* label;
    Word kind, joint, child_count, ready;
    bool replace_child{}, replace_listener{}, cold_world{}, direct{}, stop_children{};
};

struct EventFixture {
    Scene scene;
    std::array<Word, 0x200 / 4> mesh{};
    std::array<std::array<Word, 5>, 8> calls{};
    Word call_count{};
    Receiver* children[2]{};
    Receiver* replacement_children[2]{};
    Receiver* next_listener{};
    bool replace_child{}, replace_listener{}, stop_children{};
};

static EventFixture* event_fixture;

static Word packet_source(Word source) {
    if (source == reinterpret_cast<Word>(event_fixture->scene.words.data())) return 1;
    return source;
}

static void __stdcall child_invalidate(Receiver* child) {
    auto& fixture = *event_fixture;
    fixture.calls[fixture.call_count++] = {0x30, child->ordinal, fixture.scene.words[flags], 0, 0};
    if (fixture.replace_child) {
        fixture.scene.words[0x10 / 4] = reinterpret_cast<Word>(fixture.replacement_children);
        fixture.scene.words[0x14 / 4] = 2;
    }
    if (fixture.stop_children) fixture.scene.words[0x14 / 4] = 0xffffffff;
}

static void __fastcall listener(Receiver* receiver, Word code, Word* packet) {
    auto& fixture = *event_fixture;
    fixture.calls[fixture.call_count++] = {code, receiver->ordinal, packet[0], packet_source(packet[1]),
        fixture.mesh[0x1fc / 4]};
    if (receiver->ordinal == 3 && fixture.replace_listener) {
        fixture.scene.words[0x170 / 4] = reinterpret_cast<Word>(fixture.next_listener);
        packet[0] = 0x22;
        packet[1] = 0x1234;
    }
}

static void run_event(BYTE* image, const EventCase& input) {
    EventFixture fixture{};
    auto& scene = fixture.scene;
    auto& mesh = fixture.mesh;
    scene.words[0] = reinterpret_cast<Word>(image + 0x201d4);
    scene.words[0x0c / 4] = input.joint;
    scene.words[0x10 / 4] = reinterpret_cast<Word>(fixture.children);
    scene.words[0x14 / 4] = input.child_count;
    scene.words[flags] = input.ready;
    std::memcpy(scene.words.data() + local, matrix_local.data(), sizeof(Matrix));
    std::memcpy(scene.words.data() + relative, matrix_relative.data(), sizeof(Matrix));
    std::memcpy(scene.words.data() + world, matrix_world.data(), sizeof(Matrix));
    mesh[0] = reinterpret_cast<Word>(image + 0x2057c);
    mesh[1] = reinterpret_cast<Word>(image + 0x2053c);
    mesh[0x1c / 4] = reinterpret_cast<Word>(scene.words.data());
    mesh[0x1fc / 4] = 0x5a00432c;
    std::memcpy(mesh.data() + 0x164 / 4, matrix_relative.data(), sizeof(Matrix));
    scene.words[0x140 / 4] = reinterpret_cast<Word>(mesh.data() + 1);

    void* child_table[0x34 / 4]{};
    child_table[0x30 / 4] = reinterpret_cast<void*>(&child_invalidate);
    Receiver child1{child_table, 1}, child2{child_table, 2}, child6{child_table, 6};
    fixture.children[0] = &child1;
    fixture.children[1] = &child2;
    fixture.replacement_children[0] = &child1;
    fixture.replacement_children[1] = &child6;
    fixture.replace_child = input.replace_child;
    fixture.stop_children = input.stop_children;
    void* listeners[3]{};
    listeners[2] = reinterpret_cast<void*>(&listener);
    Receiver third{listeners, 3}, fourth{listeners, 4}, fifth{listeners, 5};
    scene.words[0x158 / 4] = reinterpret_cast<Word>(&third);
    scene.words[0x170 / 4] = reinterpret_cast<Word>(&fourth);
    fixture.next_listener = &fifth;
    fixture.replace_listener = input.replace_listener;

    void* parent_table[9]{};
    parent_table[0x20 / 4] = reinterpret_cast<void*>(&parent_matrix);
    scene.parent_table = parent_table;
    if (input.cold_world) scene.words[0x8 / 4] = reinterpret_cast<Word>(&scene.parent_table);
    const auto entry = reinterpret_cast<Notify>(image + 0x1ba0);
    const auto invalidate = reinterpret_cast<Invalidate>(image + 0x25a0);
    active = &scene;
    event_fixture = &fixture;
    auto* receiver = scene.words.data();
    begin_capture();
    if (input.direct) invalidate(receiver);
    else entry(receiver, receiver, input.kind);
    const Word mxcsr = end_capture();
    active = nullptr;
    event_fixture = nullptr;
    std::printf("%s %08x %08x %08x %08x %08x %02x%02x %02x%02x\n", input.label,
        scene.words[flags], scene.words[0x14 / 4], mesh[0x1fc / 4], scene.calls, mxcsr,
        unsigned(fp[5]), unsigned(fp[4]), unsigned(fp[9]), unsigned(fp[8]));
    for (Word i = local; i < flags; ++i) std::printf("%08x ", scene.words[i]);
    for (Word i = 0; i < 16; ++i) std::printf("%08x%c", mesh[0x164 / 4 + i], i == 15 ? '\n' : ' ');
    std::printf("%u", fixture.call_count);
    for (Word i = 0; i < fixture.call_count; ++i) {
        for (const Word value : fixture.calls[i]) std::printf(" %08x", value);
    }
    std::puts("");
    print_stack();
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--getter"))) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"NGI32.dll"));
    if (!image || !ngi) return 2;
    auto** fast = *reinterpret_cast<void***>(image + 0x200f4);
    if (!fast || fast[0x10 / 4] != ngi + 0x1c540) return 3;
    const auto getter = reinterpret_cast<Getter>(image + 0x2470);
    if (argc == 3) return getter_batch(getter);
    constexpr Word no_joint = 0xffffffff;
    const GetterCase cases[]{
        {"other", 3, 0, no_joint, 0x41000000, 1},
        {"local", 1, 1, 9, 0x41000000, 1},
        {"relative_cached", 0, 1, 9, 0x41008000, 1},
        {"relative_root", 0, 0, no_joint, 0x41000000, 1},
        {"relative_joint", 0, 1, 9, 0x41000000, 2, true},
        {"world_cached", 2, 1, 9, 0x41800000, 1},
        {"world_root", 2, 0, no_joint, 0x41000000, 1},
        {"world_parent", 2, 1, no_joint, 0x41000000, 2, true},
        {"world_joint", 2, 1, 9, 0x41000000, 2},
        {"world_alias", 2, 1, no_joint, 0x41000000, 2, false, world * 4},
    };
    for (const auto& c : cases) print_getter(getter, c);
    const EventCase events[]{
        {"message4", 4, 9, 1, 0x418f2d3c},
        {"message5", 5, 9, 1, 0x418f2d3c, true, true},
        {"message9", 9, 9, 1, 0x418f2d3c},
        {"message9_cold", 9, no_joint, 0, 0x41002d3c, false, false, true},
        {"message8", 8, 9, 1, 0x418f2d3c},
        {"dirty_root", 0, no_joint, 2, 0x418f2d3c, false, false, false, true},
        {"dirty_negative", 0, 9, 0x80000000, 0x418f2d3c, false, false, false, true},
        {"dirty_stop", 0, 9, 2, 0x418f2d3c, false, false, false, true, true},
    };
    for (const auto& c : events) run_event(image, c);
    return 0;
}
