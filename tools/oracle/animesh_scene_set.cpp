// AniMesh.dll RVA 0x1fb0, using the native scene broker and mesh receiver.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\animesh_scene_set.cpp /Fo:target\tmp\animesh-scene-set.obj /Fe:target\tmp\animesh-scene-set.exe
// target\tmp\animesh-scene-set.exe "%FPARKAN_GOG_ROOT%\AniMesh.dll" --cases

#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Byte = std::uint8_t;
using Matrix = std::array<Word, 16>;
constexpr Word one = 0x3f800000;
constexpr Matrix local{one,0,0,0x3fc00000, 0,one,0,0xc0000000, 0,0,one,0x40400000, 0,0,0,one};
constexpr Matrix relative{0,one,0,0x40c00000, 0xbf800000,0,0,0x40800000, 0,0,one,0x3f400000, 0,0,0,one};
constexpr Matrix world{one,0,0,0x41800000, 0,one,0,0x41200000, 0,0,one,0x3fa00000, 0,0,0,one};
constexpr Matrix input{0x40000000,0,0,0x40e00000, 0,0x40400000,0,0xc0a00000,
    0,0,0x40800000,0x3f000000, 0,0,0,one};
constexpr Matrix parent{0,0,one,0xc1000000, 0,one,0,one, 0xbf800000,0,0,0x40200000, 0,0,0,one};
constexpr Matrix joint_matrix{0x40000000,0,0,0x3f000000, 0,0x40400000,0,0xbf800000,
    0,0,0x40800000,0x40000000, 0,0,0,one};

// Input selection 0 is external, 1/2/3 are local/relative/world, 4 is null.
// Mutation bits cover parent rebinding, removal, child replacement,
// query mutation and returning a scene slot.
struct Case { Word selector, joint, parent_id, ready, input_slot, mutations, count; };
constexpr Case cases[]{
    {1,0xffffffff,2,0x41010101,1,0,2}, // equal guard
    {1,0xffffffff,2,0x41010101,0,0,2}, // signed zero
    {1,0xffffffff,2,0x41010000,1,0,2}, // cold equal
    {2,0xffffffff,0,0x41010101,0,0,2}, // root
    {2,0xffffffff,2,0x41010001,0,0,2}, // parent inverse
    {2,9,2,0x41010101,0,0,2}, // joint inverse
    {0,0xffffffff,2,0x41010101,0,0,2}, // relative, no joint
    {0,9,2,0x41010001,0,0,2}, // relative, joint
    {1,9,2,0x41010101,0,0,2}, // local, joint
    {7,9,2,0x41010101,4,0,2}, // unknown, parent
    {7,9,0,0x41010101,0,0,2}, // unknown, root
    {2,0xffffffff,2,0x41010101,0,1|4|8,2}, // rebind and query mutation
    {2,0xffffffff,2,0x41010101,0,2|4,2}, // remove parent during pre
    {0,9,2,0x41010101,0,4|8|16,2}, // query returns live slot
    {2,9,2,0x41010101,0,8|16,2}, // joint clears during query
    {2,0xffffffff,2,0x41010101,0,8,2}, // parent sets joint during query
    {1,9,2,0x41010000,0,4,2}, // cold with changing child list
    {2,0xffffffff,2,0x41000000,3,0,0xffffffff}, // cold world alias, signed count
    {1,9,2,0x41000101,0,0,2}, // post-notification performs a cold joint getter
};

struct Receiver { void** table; Word id; };
struct Trace {
    Word op, receiver, source, argument, selector, ready, joint, parent_id;
    Matrix local, relative, world;
};
struct Response {
    Word id, parent_id, joint, provider, source, count, children[4], ready, dirty, cell;
    Matrix local, relative, world, external, mesh;
    Word trace_count;
    Trace trace[32];
    Word control, status, tags, mxcsr;
    std::array<Byte, 80> st;
};
struct FpuImage { Word control, status, tags, pointers[4]; std::array<Byte, 80> st; };
static_assert(sizeof(FpuImage) == 108 && sizeof(Trace) == 224);

struct Fixture {
    std::array<Word, 0x7bc / 4> scene{};
    std::array<Word, 0x204 / 4> mesh{};
    Matrix external{input};
    std::array<Receiver, 10> objects{};
    Receiver* children[4]{};
    Receiver* replacement[4]{};
    Response response{};
    Word mutations{}, changed_query{}, cell{0x12345678};
};

static Fixture* active;
alignas(16) static Byte host[512], result[512];
static constexpr Word probe = 0x3f812345;
static Word image_base;
using Setter = void (__stdcall*)(void*, Word, const Word*);
using Broker = void (__stdcall*)(void*, Receiver*, Word);

static Word id(Receiver* object) { return object ? object->id : 0; }
static Receiver* object(Word value) { return value ? &active->objects[value] : nullptr; }
static Word source_id() { return id(reinterpret_cast<Receiver*>(active->scene[0x138 / 4])); }
static Word parent_id() { return id(reinterpret_cast<Receiver*>(active->scene[0x08 / 4])); }
static void copy_matrix(Matrix& dst, const Word* src) { std::memcpy(dst.data(), src, sizeof(dst)); }

static void record(Word op, Word receiver, Word source, Word argument, Word selector) {
    auto& f = *active;
    auto& r = f.response;
    if (r.trace_count >= 32) std::abort();
    auto& t = r.trace[r.trace_count++];
    t.op = op; t.receiver = receiver; t.source = source; t.argument = argument; t.selector = selector;
    t.ready = f.scene[0x7b8 / 4]; t.joint = f.scene[0x0c / 4]; t.parent_id = parent_id();
    copy_matrix(t.local, f.scene.data() + 0x6f8 / 4);
    copy_matrix(t.relative, f.scene.data() + 0x738 / 4);
    copy_matrix(t.world, f.scene.data() + 0x778 / 4);
}

static void callback_arithmetic() {
    Word csr;
    __asm {
        fld dword ptr [probe]
        fstp st(0)
        stmxcsr csr
    }
    csr |= 2;
    __asm ldmxcsr csr
    active->cell += 0x01010101;
}

static void replace_children() {
    auto& f = *active;
    f.scene[0x10 / 4] = reinterpret_cast<Word>(f.replacement);
    f.scene[0x14 / 4] = 3;
}

static void __stdcall notification(Receiver* receiver, Receiver* source, Word kind) {
    auto& f = *active;
    const Word receiver_id = id(receiver);
    record(1, receiver_id, id(source), kind, 0);
    callback_arithmetic();
    if (kind == 8 && (f.mutations & 3)) {
        f.scene[0x08 / 4] = reinterpret_cast<Word>(object((f.mutations & 2) ? 0 : 7));
        f.scene[0x138 / 4] = reinterpret_cast<Word>(object(6));
        f.external[3] = 0x41100000;
    }
    if (kind == 4 && receiver_id == 3 && (f.mutations & 4)) replace_children();
    if ((receiver_id == 1 || receiver_id == 6) && (kind == 8 || kind == 9)) {
        const auto broker = reinterpret_cast<Broker>(image_base + 0x1ba0);
        broker(f.scene.data(), source, kind);
    }
}

static void __stdcall invalidate(Receiver* child) {
    record(2, id(child), 0, 0, 0);
    callback_arithmetic();
    if (id(child) == 3 && (active->mutations & 4)) replace_children();
}

static void query_effect(Receiver* receiver, Word joint, Word selector, Word** out) {
    auto& f = *active;
    record(3, id(receiver), 0, joint, selector);
    callback_arithmetic();
    if ((f.mutations & 8) && !f.changed_query++) {
        f.scene[0x0c / 4] = joint == 0xffffffff ? 9 : 0xffffffff;
        f.scene[(selector == 0 ? 0x738 : 0x778) / 4 + 3] = 0x41000000;
    }
    if (f.mutations & 16) {
        *out = f.scene.data() + (selector == 0 ? 0x738 : 0x778) / 4;
    } else {
        *out = const_cast<Word*>((joint == 0xffffffff ? parent : joint_matrix).data());
    }
}

static void __stdcall parent_query(Receiver* receiver, Word selector, Word** out) {
    query_effect(receiver, 0xffffffff, selector, out);
}
static void __stdcall joint_query(Receiver* receiver, Word joint, Word selector, Word** out) {
    query_effect(receiver, joint, selector, out);
}

static bool run(BYTE* image, Word index, Response& output) {
    const auto& c = cases[index];
    alignas(16) Fixture f{};
    active = &f;
    image_base = reinterpret_cast<Word>(image);
    void* table[21]{};
    table[0x10 / 4] = reinterpret_cast<void*>(&joint_query);
    table[0x20 / 4] = reinterpret_cast<void*>(&parent_query);
    table[0x30 / 4] = reinterpret_cast<void*>(&invalidate);
    table[0x50 / 4] = reinterpret_cast<void*>(&notification);
    for (Word i = 1; i < 10; ++i) f.objects[i] = {table, i};
    f.children[0] = object(3); f.children[1] = object(4);
    f.replacement[0] = object(3); f.replacement[1] = object(5); f.replacement[2] = object(8);
    f.mutations = c.mutations;
    auto& s = f.scene;
    s[0] = image_base + 0x201d4;
    s[0x08 / 4] = reinterpret_cast<Word>(object(c.parent_id));
    s[0x0c / 4] = c.joint;
    s[0x10 / 4] = reinterpret_cast<Word>(f.children);
    s[0x14 / 4] = c.count;
    s[0x12c / 4] = reinterpret_cast<Word>(object(9));
    s[0x138 / 4] = reinterpret_cast<Word>(object(1));
    s[0x140 / 4] = reinterpret_cast<Word>(f.mesh.data() + 1);
    s[0x7b8 / 4] = c.ready;
    std::memcpy(s.data() + 0x6f8 / 4, local.data(), sizeof(local));
    std::memcpy(s.data() + 0x738 / 4, relative.data(), sizeof(relative));
    std::memcpy(s.data() + 0x778 / 4, world.data(), sizeof(world));
    if (index == 1) { f.external = local; f.external[2] = 0x80000000; }
    f.mesh[0] = image_base + 0x2057c;
    f.mesh[1] = image_base + 0x2053c;
    f.mesh[0x1c / 4] = reinterpret_cast<Word>(s.data());
    f.mesh[0x1fc / 4] = 0x5a00432c;
    std::memcpy(f.mesh.data() + 0x164 / 4, relative.data(), sizeof(relative));
    const Word* matrix = nullptr;
    switch (c.input_slot) {
        case 0: matrix = f.external.data(); break;
        case 1: matrix = s.data() + 0x6f8 / 4; break;
        case 2: matrix = s.data() + 0x738 / 4; break;
        case 3: matrix = s.data() + 0x778 / 4; break;
        default: break;
    }
    FpuImage before{}, after{};
    before.control = 0x007f;
    before.status = 0x0120;
    before.tags = 0xffff;
    Word csr = 0x1fa2;
    auto* entry = reinterpret_cast<Setter>(image + 0x1fb0);
    auto* scene = s.data();
    const Word selector = c.selector;
    __asm {
        fxsave host
        ldmxcsr csr
        frstor before
        push matrix
        push selector
        push scene
        call entry
        fxsave result
        fnsave after
        fxrstor host
    }
    auto& r = f.response;
    r.id = index; r.parent_id = parent_id(); r.joint = s[0x0c / 4];
    r.provider = id(reinterpret_cast<Receiver*>(s[0x12c / 4])); r.source = source_id();
    r.count = s[0x14 / 4];
    auto** listed = reinterpret_cast<Receiver**>(s[0x10 / 4]);
    for (unsigned i = 0; i < 4; ++i) r.children[i] = id(listed[i]);
    r.ready = s[0x7b8 / 4]; r.dirty = (f.mesh[0x1fc / 4] >> 8) & 255; r.cell = f.cell;
    copy_matrix(r.local, s.data() + 0x6f8 / 4);
    copy_matrix(r.relative, s.data() + 0x738 / 4);
    copy_matrix(r.world, s.data() + 0x778 / 4);
    r.external = f.external;
    copy_matrix(r.mesh, f.mesh.data() + 0x164 / 4);
    r.control = after.control & 0xffff; r.status = after.status & 0xffff; r.tags = after.tags & 0xffff;
    std::memcpy(&r.mxcsr, result + 24, sizeof(r.mxcsr));
    r.st = after.st;
    output = r;
    active = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX | SEM_NOOPENFILEERRORBOX);
    if (argc != 3 || std::wcscmp(argv[2], L"--cases")) return 1;
    auto* image = reinterpret_cast<BYTE*>(load_gog_animesh_image(argv[1]));
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"NGI32.dll"));
    if (!image || !ngi) return 2;
    auto** fast = *reinterpret_cast<void***>(image + 0x200f4);
    if (!fast || fast[0x5c / 4] != ngi + 0x1d9a0) return 3;
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    for (Word i = 0; i < std::size(cases); ++i) {
        Response output{};
        if (!run(image, i, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
    if (std::fflush(stdout)) return 6;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
