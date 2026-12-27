// AniMesh.dll 0x1ba0. The x86 call supplies an explicit incoming EAX.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
using Request = std::array<W, 5>;
using Reply = std::array<W, 27>;
struct Subscriber { W* table; W id; };
struct Fixture {
    Request input{};
    std::array<W, 0x180 / 4> scene{};
    std::array<W, 13> scene_table{}, subscriber_table{};
    std::array<Subscriber, 4> subscribers{};
    Reply reply{};
    W count{};
    W* packet_address{};
    void slot(W offset, W id) {
        scene[offset / 4] = id ? reinterpret_cast<W>(&subscribers[id - 1]) : 0;
    }
    W id(W offset) const {
        const W address = scene[offset / 4];
        if (!address) return 0;
        for (const auto& s : subscribers) if (address == reinterpret_cast<W>(&s)) return s.id;
        std::abort();
    }
    void event(std::array<W, 5> row) {
        if (count >= 4) std::abort();
        std::memcpy(reply.data() + 7 + count++ * 5, row.data(), sizeof(row));
    }
};
static Fixture* active;

static W __stdcall invalidate(W* scene) {
    auto& f = *active;
    if (scene != f.scene.data()) std::abort();
    f.event({0, 0, 0, 0, 0});
    if (f.input[2] & 1) f.slot(0x140, 4);
    return 0x80001234u ^ f.input[1];
}
static W __fastcall notify(Subscriber* subscriber, W code, W* packet) {
    auto& f = *active;
    const W id = subscriber->id;
    if (code != 0x15 || !id || id > 4) std::abort();
    if (f.packet_address && f.packet_address != packet) std::abort();
    f.packet_address = packet;
    f.event({1, id, code, packet[0], packet[1]});
    if ((f.input[2] & 2) && id == 1) f.slot(0x158, 4);
    if ((f.input[2] & 4) && id == 2) f.slot(0x170, 1);
    if (f.input[2] & 8) {
        packet[0] ^= 0x80000001u;
        packet[1] += 0x12345678u;
    }
    f.reply[5] = packet[0]; f.reply[6] = packet[1];
    return 0x90000000u ^ (id * 0x10001u) ^ packet[0] ^ packet[1];
}
static Reply run(BYTE* image, Request input) {
    if (input[0] > 7 || input[2] > 15) std::abort();
    Fixture f{};
    f.input = input;
    f.scene_table[0x30 / 4] = reinterpret_cast<W>(&invalidate);
    f.subscriber_table[8 / 4] = reinterpret_cast<W>(&notify);
    f.scene[0] = reinterpret_cast<W>(f.scene_table.data());
    for (W i = 0; i < 4; ++i) f.subscribers[i] = {f.subscriber_table.data(), i + 1};
    for (W i = 0; i < 3; ++i) f.slot(0x140 + 0x18 * i, (input[0] & (1u << i)) ? i + 1 : 0);
    const auto scene_before = f.scene;
    const auto scene_table_before = f.scene_table;
    const auto subscriber_table_before = f.subscriber_table;
    const auto subscribers_before = f.subscribers;
    W entry = reinterpret_cast<W>(image + 0x1ba0);
    W receiver = reinterpret_cast<W>(f.scene.data()), source = input[3], kind = input[1];
    W seed = input[4], result;
    active = &f;
    __asm {
        push kind
        push source
        push receiver
        mov eax, seed
        call dword ptr [entry]
        mov result, eax
    }
    active = nullptr;
    for (W i = 0; i < f.scene.size(); ++i) {
        const W offset = i * 4;
        if (offset != 0x140 && offset != 0x158 && offset != 0x170 && f.scene[i] != scene_before[i])
            std::abort();
    }
    if (f.scene_table != scene_table_before || f.subscriber_table != subscriber_table_before)
        std::abort();
    for (W i = 0; i < f.subscribers.size(); ++i) {
        if (f.subscribers[i].table != subscribers_before[i].table ||
            f.subscribers[i].id != subscribers_before[i].id) std::abort();
    }
    f.reply[0] = result; f.reply[1] = f.count;
    for (W i = 0; i < 3; ++i) f.reply[2 + i] = f.id(0x140 + 0x18 * i);
    return f.reply;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Request request;
        const auto n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(request)) return 5;
        const Reply reply = run(reinterpret_cast<BYTE*>(module), request);
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 6;
    }
}
