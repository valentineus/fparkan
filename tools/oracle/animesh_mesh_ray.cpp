// AniMesh.dll 0x13fe0, with native 0x8b30/0x7e90/0x15b60/0x15ca0.
// Build x86 /std:c++20 /EHsc /W4 /WX /Od /MT. Binary stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
static_assert(sizeof(void*) == 4);
constexpr W RequestWords = 90, ReplyWords = 57;
using Request = std::array<W, RequestWords>;
struct Reply {
    W result, calls, callback_cache[21], cache[21], output[9];
    W control, status, tags, mxcsr;
    BYTE registers[80];
};
struct FloatState {
    W control, status, tags, pointers[4];
    BYTE registers[80];
    W mxcsr;
};
static_assert(sizeof(Reply) == ReplyWords * 4 + 80);
static_assert(offsetof(FloatState, mxcsr) == 108);

static W address(const void* p) { return reinterpret_cast<W>(p); }
static W get32(const void* p) { W x; std::memcpy(&x, p, 4); return x; }
static void put32(void* p, W x) { std::memcpy(p, &x, 4); }
static void put16(void* p, W x) { const auto y = static_cast<std::uint16_t>(x); std::memcpy(p, &y, 2); }

struct Fixture {
    alignas(16) std::array<BYTE, 0x2c0> mesh{};
    alignas(16) std::array<BYTE, 0x130> node{}, model{};
    alignas(4) std::array<BYTE, 38> res1{};
    BYTE pad0[2]{};
    alignas(4) std::array<BYTE, 0x44> slot{};
    alignas(4) std::array<BYTE, 0x14> batch{};
    alignas(4) std::array<BYTE, 0x10> descriptor{};
    alignas(16) std::array<W, 9> positions{};
    std::array<std::uint16_t, 3> indices{0, 1, 2};
    BYTE pad1[2]{};
    std::array<W, 10> scene_table{};
    std::array<W, 1> scene{};
    std::array<W, 9> output{};
    Reply reply{};
    W id{}, mutate{};
    BYTE pad2[8]{};
    BYTE* receiver() { return mesh.data() + 4; }
    void init(const Request& q);
};
static Fixture* active = nullptr;

static W __fastcall scene_id(void* self, void*) {
    Fixture& f = *active;
    if (self != f.scene.data()) return 0xffffffff;
    ++f.reply.calls;
    std::memcpy(f.reply.callback_cache, f.receiver() + 0x268, 21 * 4);
    if (f.mutate) put32(f.receiver() + 0x268, get32(f.receiver() + 0x268) ^ 0x80000000u);
    return f.id;
}

void Fixture::init(const Request& q) {
    BYTE* r = receiver();
    id = q[3]; mutate = q[4];
    put32(mesh.data() + 0x1a8, address(node.data())); put32(mesh.data() + 0x1ac, q[8]);
    // 0x8b30's +0x1bc count stays zero, so its empty refresh path is safe.
    put32(node.data() + 8, 0); put32(node.data() + 0x14, q[0]);
    put32(node.data() + 0x1c, 0); put32(node.data() + 0x12c, address(model.data()));
    std::memcpy(node.data() + 0x20, q.data() + 24, 16 * 4);
    res1.fill(0xff); put16(res1.data(), q[5]); put16(res1.data() + 8, q[9] ? 0 : 0xffff);
    put32(model.data(), address(res1.data())); put32(model.data() + 8, address(slot.data()));
    put32(model.data() + 0xc, address(positions.data())); put32(model.data() + 0x24, address(descriptor.data()));
    put32(model.data() + 0x28, address(batch.data())); put32(model.data() + 0x2c, address(indices.data()));
    put16(slot.data(), 0); put16(slot.data() + 2, 1); put16(slot.data() + 4, 0); put16(slot.data() + 6, 1);
    std::memcpy(slot.data() + 0x20, q.data() + 52, 4 * 4);
    put32(batch.data(), q[6]); put16(batch.data() + 8, 3); put32(batch.data() + 0xa, 0);
    put16(batch.data() + 0xe, 3); put32(batch.data() + 0x10, 0);
    put16(descriptor.data(), q[7]);
    for (W i = 0; i < 3; ++i) put16(descriptor.data() + 8 + 2 * i, q[49 + i]);
    std::memcpy(positions.data(), q.data() + 40, 9 * 4);
    std::memcpy(r + 0x154, q.data() + 10, 3 * 4);
    std::memcpy(r + 0x268, q.data() + 56, 21 * 4);
    std::memcpy(output.data(), q.data() + 77, 9 * 4);
    scene_table[9] = address(&scene_id); scene[0] = address(scene_table.data());
    put32(r + 0x18, address(scene.data()));
}

static void run(const BYTE* base, const Request& q, const BYTE* registers, Reply& reply) {
    Fixture f{}; f.init(q);
    FloatState fp{q[86], q[87], q[88], {}, {}, q[89]};
    std::memcpy(fp.registers, registers, 80);
    const BYTE* entry = base + 0x13fe0;
    BYTE* receiver = f.receiver();
    const W* origin = q.data() + 13;
    const W* masks = q.data() + 16;
    W* output = q[2] ? f.output.data() : nullptr;
    const W mode = q[1];
    alignas(16) BYTE saved[512];
    W result;
    active = &f;
    __asm {
        fxsave saved
        lea eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        push output
        push masks
        push origin
        mov edx, mode
        mov ecx, receiver
        call entry
        mov result, eax
        lea eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    active = nullptr;
    f.reply.result = result;
    std::memcpy(f.reply.cache, receiver + 0x268, sizeof(f.reply.cache));
    std::memcpy(f.reply.output, f.output.data(), sizeof(f.reply.output));
    f.reply.control = fp.control & 0xffff; f.reply.status = fp.status & 0xffff;
    f.reply.tags = fp.tags & 0xffff; f.reply.mxcsr = fp.mxcsr;
    std::memcpy(f.reply.registers, fp.registers, 80);
    reply = f.reply;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!module || !ngi) return 3;
    const BYTE* base = reinterpret_cast<const BYTE*>(module);
    const W table = get32(base + 0x200f4);
    if (!table || get32(reinterpret_cast<void*>(table + 0x78)) != address(ngi + 0x1d280) ||
        get32(reinterpret_cast<void*>(table + 0x1c)) != address(ngi + 0x240a0)) return 4;
    // Initialize the shared normal scale through its native initializer.
    reinterpret_cast<void (*)()>(const_cast<BYTE*>(base + 0xc630))();
    if (get32(base + 0x26418) != 0x38000100) return 5;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 6;
    for (;;) {
        Request q; BYTE registers[80];
        const auto n = std::fread(q.data(), 1, sizeof(q), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(q) || std::fread(registers, 1, 80, stdin) != 80 ||
            q[2] > 1 || q[4] > 1 || q[8] > 1 || q[9] > 1 ||
            (q[1] & ~0xcu) > 2 || q[86] != 0x007f || (q[89] & ~0xffffu) ||
            (q[89] & 0x1f80) != 0x1f80) return 7;
        Reply reply{};
        run(base, q, registers, reply);
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 8;
    }
}
