// AniMesh.dll RVA 0x7e90, with a real 0x124d0 slot lookup and mutable visitors.
// Build for x86 with /std:c++20 /EHsc /W4 /WX /Od /MT. Binary stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
static_assert(sizeof(void*) == 4);
constexpr W Nodes = 4, Slots = 4, Batches = 6, Descriptors = 64, MaxEvents = 128, EventWords = 9;
constexpr W ResponseWords = 2 + MaxEvents * EventWords + 1 + Nodes * 2 + Slots + Batches * 3 + Descriptors;
using Request = std::array<W, 9>;
using Response = std::array<W, ResponseWords>;
using Scan = W (__fastcall*)(void*, void*, const W*, void*);

static W hash(W seed, W index) {
    W x = seed ^ index * 0x9e3779b9u;
    x ^= x << 13; x ^= x >> 17; x ^= x << 5;
    return x;
}
static W get32(const void* p) { W v; std::memcpy(&v, p, sizeof(v)); return v; }
static std::uint16_t get16(const void* p) { std::uint16_t v; std::memcpy(&v, p, sizeof(v)); return v; }
static void put32(void* p, W v) { std::memcpy(p, &v, sizeof(v)); }
static void put16(void* p, std::uint16_t v) { std::memcpy(p, &v, sizeof(v)); }
static W address(const void* p) { return reinterpret_cast<W>(p); }

struct Fixture {
    alignas(16) std::array<W, 0x1b0 / 4> mesh{};
    alignas(16) std::array<W, Nodes * 0x130 / 4> nodes{};
    alignas(16) std::array<W, 0x130 / 4> model{};
    alignas(4) std::array<BYTE, Nodes * 38> res1{};
    alignas(4) std::array<W, Slots * 17> slots{};
    alignas(4) std::array<W, Batches * 5> batches{};
    alignas(4) std::array<W, Descriptors * 4> descriptors{};
    alignas(16) std::array<W, 128 * 3> positions{};
    alignas(4) std::array<std::uint16_t, 128> indices{};
    std::array<W, 3> vtable{};
    std::array<W, 0x2c / 4> visitor{};
    Response reply{};
    W seed{}, events{};
    bool failed{};

    BYTE* node(W i) { return reinterpret_cast<BYTE*>(nodes.data()) + i * 0x130; }
    BYTE* slot(W i) { return reinterpret_cast<BYTE*>(slots.data()) + i * 0x44; }
    BYTE* batch(W i) { return reinterpret_cast<BYTE*>(batches.data()) + i * 0x14; }
    BYTE* descriptor(W i) { return reinterpret_cast<BYTE*>(descriptors.data()) + i * 0x10; }

    void init(W s) {
        seed = s;
        mesh[0x1a8 / 4] = address(nodes.data());
        mesh[0x1ac / 4] = (s >> 3) % 5;
        model[0] = address(res1.data()); model[2] = address(slots.data());
        model[0xc / 4] = address(positions.data()); model[0x24 / 4] = address(descriptors.data());
        model[0x28 / 4] = address(batches.data()); model[0x2c / 4] = address(indices.data());
        res1.fill(0xff);
        for (W i = 0; i < Nodes; ++i) {
            BYTE* n = node(i);
            put32(n + 8, i); put32(n + 0x14, hash(s, 200 + i));
            put32(n + 0x1c, hash(s, 210 + i) % 3); put32(n + 0x12c, address(model.data()));
            BYTE* r = res1.data() + i * 38;
            put16(r, static_cast<std::uint16_t>(hash(s, 10 + i) & 15));
            for (W stage = 0; stage < 3; ++stage) {
                const W index = hash(s, 20 + 3 * i + stage) & 7 ? (i + stage) % Slots : 0xffff;
                put16(r + 8 + 10 * stage, static_cast<std::uint16_t>(index));
            }
        }
        for (W i = 0; i < Slots; ++i) {
            BYTE* p = slot(i);
            put16(p, static_cast<std::uint16_t>(hash(s, 50 + i) % 8));
            put16(p + 4, static_cast<std::uint16_t>(hash(s, 60 + i) % 3));
            put16(p + 6, static_cast<std::uint16_t>(hash(s, 70 + i) % 4));
        }
        for (W i = 0; i < Batches; ++i) {
            BYTE* p = batch(i);
            put16(p, static_cast<std::uint16_t>(hash(s, 80 + i) & 15));
            put16(p + 2, static_cast<std::uint16_t>(hash(s, 90 + i) & 3));
            put16(p + 6, static_cast<std::uint16_t>(i));
            put16(p + 8, static_cast<std::uint16_t>(hash(s, 100 + i) % 9));
            put32(p + 0xa, i * 12); put16(p + 0xe, 12); put32(p + 0x10, i * 8);
        }
        for (W i = 0; i < Descriptors; ++i)
            put16(descriptor(i), static_cast<std::uint16_t>(hash(s, 120 + i) & 15));
    }

    W emit(W kind, void* receiver) {
        if (receiver != visitor.data() || events >= MaxEvents) { failed = true; return 0; }
        const W ordinal = visitor[7], slot_index = (visitor[2] - address(slots.data())) / 0x44;
        if (ordinal >= Nodes || slot_index >= Slots) { failed = true; return 0; }
        const W authored = get32(node(ordinal) + 8);
        W row[EventWords] = {kind, ordinal, authored, slot_index, 0xffffffffu, 0xffffffffu,
                             0xffffffffu, 0xffffffffu, 0xffffffffu};
        if (kind) {
            row[4] = visitor[8]; row[5] = kind == 2 ? visitor[9] : 0;
            row[6] = visitor[10]; row[7] = (visitor[6] - address(indices.data())) / 2;
            row[8] = (visitor[5] - address(positions.data())) / 12;
            if (row[4] >= Batches || row[6] >= Descriptors) { failed = true; return 0; }
        }
        std::memcpy(reply.data() + 2 + events * EventWords, row, sizeof(row));
        ++events;
        if (kind == 0 && (seed & 0x100)) {
            BYTE* p = slot(slot_index);
            put16(p, static_cast<std::uint16_t>((get16(p) + 1) % 8));
            put32(node(ordinal) + 0x14, get32(node(ordinal) + 0x14) ^ 1);
        }
        if (kind == 1 && (seed & 0x200)) {
            BYTE* p = batch(row[4]);
            put16(p + 8, static_cast<std::uint16_t>((get16(p + 8) + 1) % 9));
            put32(p + 0xa, get32(p + 0xa) ^ 3); put32(p + 0x10, get32(p + 0x10) ^ 3);
        }
        if (kind == 2 && (seed & 0x800) && row[6] + 1 < Descriptors) {
            BYTE* p = descriptor(row[6] + 1);
            put16(p, static_cast<std::uint16_t>(get16(p) ^ 1));
        }
        if (events == 1 && (seed & 0x400)) mesh[0x1ac / 4] = (seed >> 12) % 5;
        constexpr W results[] = {0x100, 0, 0x101, 1};
        return results[hash(seed, 0x1000 + events) & 3];
    }

    void finish(W hit) {
        reply[0] = hit; reply[1] = events;
        W out = 2 + MaxEvents * EventWords;
        reply[out++] = mesh[0x1ac / 4];
        for (W i = 0; i < Nodes; ++i) reply[out++] = get32(node(i) + 0x14);
        for (W i = 0; i < Nodes; ++i) reply[out++] = get32(node(i) + 0x1c);
        for (W i = 0; i < Slots; ++i) reply[out++] = get16(slot(i));
        for (W i = 0; i < Batches; ++i) {
            BYTE* p = batch(i);
            reply[out++] = get16(p + 8); reply[out++] = get32(p + 0xa); reply[out++] = get32(p + 0x10);
        }
        for (W i = 0; i < Descriptors; ++i) reply[out++] = get16(descriptor(i));
        if (out != ResponseWords) failed = true;
    }
};

static Fixture* active = nullptr;
static W __fastcall on_node(void* receiver, void*) { return active->emit(0, receiver); }
static W __fastcall on_batch(void* receiver, void*) { return active->emit(1, receiver); }
static W __fastcall on_triangle(void* receiver, void*) { return active->emit(2, receiver); }

struct SphereRequest {
    W flags, active, axis, scale[3], origin[3], world[16], sphere[4];
    W control, status, tags, mxcsr;
    BYTE registers[80];
};
struct SphereReply {
    W hit, scale_active, control, status, tags, mxcsr;
    BYTE registers[80];
};
struct FloatState {
    W control, status, tags, pointers[4];
    BYTE registers[80];
    W mxcsr;
};
static_assert(sizeof(SphereRequest) == 212 && sizeof(SphereReply) == 104);
static_assert(offsetof(FloatState, mxcsr) == 108);

static void sphere(const BYTE* base, const SphereRequest& q, SphereReply& reply) {
    alignas(16) W node[0x130 / 4]{}, slot[0x44 / 4]{}, visitor[0x9c / 4]{};
    const W unit[3] = {0x3f800000, 0x3f800000, 0x3f800000};
    node[0x14 / 4] = q.flags;
    std::memcpy(node + 0x20 / 4, q.world, sizeof(q.world));
    std::memcpy(slot + 0x20 / 4, q.sphere, sizeof(q.sphere));
    visitor[1] = address(node); visitor[2] = address(slot);
    std::memcpy(visitor + 0x78 / 4, q.scale, sizeof(q.scale));
    visitor[0x84 / 4] = q.active;
    std::memcpy(visitor + 0x88 / 4, q.origin, sizeof(q.origin));
    visitor[0x98 / 4] = q.axis;
    FloatState fp{q.control, q.status, q.tags, {}, {}, q.mxcsr};
    std::memcpy(fp.registers, q.registers, sizeof(fp.registers));
    const BYTE* scale_entry = base + 0xe3e0;
    const BYTE* sphere_entry = base + 0x15b60;
    const W* scale = q.scale;
    alignas(16) BYTE saved[512];
    W equal, hit;
    __asm {
        fxsave saved
        lea eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        mov ecx, scale
        lea edx, unit
        call scale_entry
        mov equal, eax
        lea ecx, visitor
        call sphere_entry
        mov hit, eax
        lea eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    reply.hit = hit & 0xff; reply.scale_active = equal == 0;
    reply.control = fp.control & 0xffff; reply.status = fp.status & 0xffff;
    reply.tags = fp.tags & 0xffff; reply.mxcsr = fp.mxcsr;
    std::memcpy(reply.registers, fp.registers, sizeof(reply.registers));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--sphere"))) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    if (argc == 3) {
        const auto ngi = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
        const BYTE* base = reinterpret_cast<const BYTE*>(module);
        const W table = get32(base + 0x200f4);
        if (!ngi || !table || get32(reinterpret_cast<const void*>(table + 0x18)) != address(ngi + 0x23fc0)) return 7;
        for (;;) {
            SphereRequest request;
            const auto n = std::fread(&request, 1, sizeof(request), stdin);
            if (!n && std::feof(stdin)) return 0;
            if (n != sizeof(request) || request.active > 1 || request.axis > 2 || request.control != 0x007f ||
                (request.mxcsr & ~0xffffu) || (request.mxcsr & 0x1f80) != 0x1f80) return 8;
            SphereReply reply{};
            sphere(base, request, reply);
            if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 9;
        }
    }
    const auto scan = reinterpret_cast<Scan>(reinterpret_cast<BYTE*>(module) + 0x7e90);
    for (;;) {
        Request request;
        const auto n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(request)) return 5;
        Fixture fixture{}; fixture.init(request[0]);
        fixture.vtable = {address(&on_node), address(&on_batch), address(&on_triangle)};
        fixture.visitor[0] = address(fixture.vtable.data()); active = &fixture;
        const W result = scan(fixture.mesh.data(), nullptr, request.data() + 1, fixture.visitor.data());
        fixture.finish(result); active = nullptr;
        if (fixture.failed || std::fwrite(fixture.reply.data(), 1, sizeof(fixture.reply), stdout) != sizeof(fixture.reply)) return 6;
    }
}
