// x86 witness for iron3d.dll RVA 0x91cd0.
// Build: cl /nologo /std:c++20 /O2 /W4 /WX /MT /EHsc tools/oracle/iron3d_aim_target.cpp /link /OUT:target/oracle/iron3d_aim_target.exe
// Binary stdin contains fixed-size requests. Binary stdout contains replies.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdlib>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = std::uint32_t;
using Dispatch = Word (__fastcall*)(void*, void*);
constexpr std::array<BYTE, 32> sha{
    0xd1,0xdc,0x4e,0xa8,0x53,0x5e,0x20,0x69,0xb0,0xa0,0x5c,0x9e,0x8b,0xe2,0x72,0x4d,
    0xd4,0x38,0xba,0x44,0xcc,0xa7,0xa8,0x30,0x07,0xd8,0xb2,0xe5,0x0f,0x9e,0x35,0xfa,
};
constexpr unsigned rows = 8, owner_words = 3 + 2 * rows;
constexpr unsigned request_words = 6 + 2 * owner_words;
constexpr unsigned max_events = 1 + rows * 3, reply_words = 2 + max_events * 5;

template<typename T> void write(void* address, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(address) + offset, &value, sizeof(value));
}

struct Fixture;
struct Interface { void** table; Fixture* fixture; unsigned owner; };
struct Owner {
    std::array<BYTE, 0x74> data{};
    // The latched row count can come from the other owner after a callback.
    std::array<BYTE, (2 * rows + 1) * 0x24> records{};
    std::array<void*, 0x54 / 4> control_table{};
    std::array<void*, 0x1c / 4> man_table{};
    std::array<void*, 0x28 / 4> scene_table{};
    Interface control{}, man{}, scene{};
    std::array<BYTE, 0x40> selected{};
};

struct Fixture {
    std::array<Owner, 2> owners{};
    std::array<BYTE, 8> receiver{};
    std::array<Word, reply_words> reply{};
    const std::array<Word, request_words>& request;
    unsigned current{}, events{};

    explicit Fixture(const std::array<Word, request_words>& r) : request(r) {}

    void select(unsigned index) {
        current = index;
        write(receiver.data(), 0, owners[index].data.data());
    }
    void change(unsigned mode) {
        if (mode == 1 || mode == 2) select(mode - 1);
        else if (mode == 3) select(current ^ 1);
    }
    void event(Word kind, Word owner, Word arg, Word id, Word node) {
        if (events >= max_events) std::abort();
        const unsigned at = 2 + 5 * events++;
        reply[at] = kind; reply[at+1] = owner; reply[at+2] = arg;
        reply[at+3] = id; reply[at+4] = node;
    }
    static Word __fastcall scene_id(Interface* self, void*) {
        auto& f = *self->fixture;
        const Word id = f.request[6 + self->owner * owner_words + 2];
        f.event(1, self->owner, 0, 0, 0);
        f.change(f.request[1]);
        return id;
    }
    static Word __stdcall count(Interface* self) {
        auto& f = *self->fixture;
        const Word value = f.request[6 + self->owner * owner_words + 1];
        f.event(2, self->owner, 0, 0, 0);
        f.change(f.request[2]);
        return value;
    }
    static Word __stdcall flags(Interface* self, Word row) {
        auto& f = *self->fixture;
        if (row >= rows) std::abort();
        const Word value = f.request[6 + self->owner * owner_words + 3 + row];
        f.event(3, self->owner, row, 0, 0);
        f.change(f.request[3]);
        return value;
    }
    static Word __stdcall publish(Interface* self, Word row, Word id, Word node) {
        auto& f = *self->fixture;
        f.event(4, self->owner, row, id, node);
        f.change(f.request[4]);
        return 0xdeadbeef; // The caller discards this return.
    }
    bool init() {
        if (request[0] > 2 || request[5] > 1) return false;
        for (unsigned i=1; i<=4; ++i) if (request[i] > 3) return false;
        for (unsigned i=0; i<owners.size(); ++i) {
            auto& o = owners[i];
            const unsigned at = 6 + i * owner_words;
            const auto span = static_cast<std::int32_t>(request[at]);
            if (span < -static_cast<int>(rows * 0x24) ||
                span > static_cast<int>(rows * 0x24 + 0x23)) return false;
            o.control_table[0x50/4] = reinterpret_cast<void*>(count);
            o.control_table[0x34/4] = reinterpret_cast<void*>(publish);
            o.man_table[0x18/4] = reinterpret_cast<void*>(flags);
            o.scene_table[0x24/4] = reinterpret_cast<void*>(scene_id);
            o.control = {o.control_table.data(), this, i};
            o.man = {o.man_table.data(), this, i};
            o.scene = {o.scene_table.data(), this, i};
            BYTE* start = o.records.data() + (span < 0 ? rows * 0x24 : 0);
            for (unsigned row=0; row<rows; ++row) {
                const Word physical = request[at + 3 + rows + row];
                if (physical > 7 && physical < 0x7fffffff) return false;
                write(start, row * 0x24 + 8, physical);
            }
            write(o.data.data(), 0x50, &o.man);
            write(o.data.data(), 0x60, &o.control);
            write(o.data.data(), 0x6c, start);
            write(o.data.data(), 0x70, start + span);
            write(o.selected.data(), 0x3c, &o.scene);
        }
        select(request[5]);
        BYTE* selected = request[0] ? owners[request[0]-1].selected.data() : nullptr;
        write(receiver.data(), 4, selected);
        return true;
    }
};

// Compose the three real readers for the four weapon rows. Only the selected
// scene and the receiving Control target slot are observed at their interfaces.
bool hero_batch(Dispatch dispatch, BYTE* world, BYTE* control) {
    BYTE* count;
    std::memcpy(&count, control + 0x3d1fc + 0x50, sizeof(count));
    if (count != control + 0x8860) return false;
    std::array<Word, 7> input{};
    for (;;) {
        const auto n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (n == 0 && std::feof(stdin)) return true;
        if (n != sizeof(input) || input[0] > 1 || input[2] > 18) return false;
        std::array<Word, request_words> request{};
        request[0] = input[0];
        request[6] = 4 * 0x24;
        request[8] = input[1];
        Fixture fixture(request);
        if (!fixture.init()) return false;
        auto& owner = fixture.owners[0];
        std::array<BYTE, 0x170> man{};
        std::array<BYTE, 0x5b8> inner{};
        struct Outer { Interface api; BYTE unused[0x30 - sizeof(Interface)]; BYTE* object; };
        Outer outer{owner.control, {}, inner.data()};
        owner.man_table[0x18/4] = world + 0xf000;
        owner.control_table[0x50/4] = count;
        write(man.data(), 0, owner.man_table.data());
        write(inner.data(), 0, control + 0x3d1b4);
        write(inner.data(), 0x5b4, input[2]);
        write(owner.data.data(), 0x50, man.data());
        write(owner.data.data(), 0x60, &outer.api);
        for (unsigned i = 0; i < 4; ++i) {
            write(owner.records.data(), i * 0x24 + 8, 10u + i);
            write(man.data(), 0x58 + (10 + i) * 4, input[3 + i]);
        }
        const auto before = man;
        fixture.reply[0] = dispatch(fixture.receiver.data(), nullptr);
        if (man != before) return false;
        fixture.reply[1] = fixture.events;
        if (std::fwrite(fixture.reply.data(), 1, sizeof(fixture.reply), stdout) != sizeof(fixture.reply)) return false;
    }
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && !(argc == 5 && std::wcscmp(argv[2], L"--hero") == 0)) return 2;
    const HMODULE image = map_gog_image(argv[1], 1175552, sha);
    if (!image) return 2;
    const auto dispatch = reinterpret_cast<Dispatch>(reinterpret_cast<BYTE*>(image) + 0x91cd0);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    if (argc == 5) {
        const HMODULE world = map_gog_image(argv[3], 208896, {
            0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
            0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e});
        const HMODULE control = map_gog_image(argv[4], 299008, {
            0xbc,0xb8,0x63,0x18,0x08,0x90,0x28,0x54,0x8a,0x17,0x8b,0x03,0xa2,0x1a,0xcc,0xdc,
            0xe1,0x5d,0xf0,0xcc,0x85,0xdd,0xd9,0x16,0x74,0xcf,0x3c,0x2f,0x55,0x01,0x2c,0x6e});
        if (!world || !control) return 2;
        const bool ok = hero_batch(dispatch, reinterpret_cast<BYTE*>(world), reinterpret_cast<BYTE*>(control));
        FreeLibrary(control);
        FreeLibrary(world);
        FreeLibrary(image);
        return ok ? 0 : 7;
    }
    std::array<Word, request_words> request{};
    for (;;) {
        const auto n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (n == 0 && std::feof(stdin)) break;
        if (n != sizeof(request)) return 3;
        Fixture fixture(request);
        if (!fixture.init()) return 4;
        std::array<BYTE, sizeof(fixture.owners)> owners_before{};
        std::array<BYTE, 4> selected_before{};
        std::memcpy(owners_before.data(), fixture.owners.data(), owners_before.size());
        std::memcpy(selected_before.data(), fixture.receiver.data() + 4, selected_before.size());
        fixture.reply[0] = dispatch(fixture.receiver.data(), nullptr);
        if (std::memcmp(owners_before.data(), fixture.owners.data(), owners_before.size()) != 0 ||
            std::memcmp(selected_before.data(), fixture.receiver.data() + 4, selected_before.size()) != 0) return 6;
        fixture.reply[1] = fixture.events;
        if (std::fwrite(fixture.reply.data(), 1, sizeof(fixture.reply), stdout) != sizeof(fixture.reply)) return 5;
    }
    FreeLibrary(image);
    return 0;
}
