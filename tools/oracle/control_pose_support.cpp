// Standalone 32-bit Control.dll 0x19df0 oracle with a controlled mesh provider.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

namespace {
using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Fpu = std::array<BYTE, 108>;
using Matrix = std::array<Word, 16>;
using Member = std::array<Word, 4>;
using Reference = std::array<Word, 23>;
constexpr unsigned MaxStates = 2;
constexpr unsigned MaxContacts = 2;
constexpr unsigned MaxEvents = 48;
constexpr Word Scratch = 0x6e629529;

struct State {
    std::array<Word, 4> endpoints;
    std::array<Member, MaxContacts> contacts;
};
struct Point {
    Word node, authored_node_08;
    Vec position, direction;
};
struct Request {
    Word states, physical_states, contacts, capacity;
    std::array<State, MaxStates + 1> state;
    std::array<Point, MaxContacts> point;
    std::array<Matrix, MaxContacts> matrices;
    std::array<Word, MaxContacts> flags;
    Vec scale;
    std::array<Vec, 2> pivots;
    Word mxcsr;
    Fpu fp;
};
struct Event {
    Word kind;
    std::array<Word, 4> args;
    Word mxcsr;
    Fpu fp;
};
struct Response {
    Word count, capacity, event_count;
    std::array<Word, 5> defaults;
    std::array<Reference, MaxContacts> refs;
    std::array<std::array<Word, 14>, MaxStates + 1> samples;
    std::array<std::array<Member, MaxContacts>, MaxStates + 1> contacts;
    std::array<Word, MaxContacts> flags;
    Word mxcsr;
    Fpu fp;
    std::array<Event, MaxEvents> events;
};
static_assert(sizeof(void*) == 4);
static_assert(sizeof(Fpu) == 108 && sizeof(Event) == 132);
static_assert(sizeof(Request) == 508 && sizeof(Response) == 6936);

template<class T>
static void put(BYTE* target, unsigned offset, const T& value) {
    std::memcpy(target + offset, &value, sizeof(value));
}
template<class T>
static T get(const BYTE* source, unsigned offset) {
    T value;
    std::memcpy(&value, source + offset, sizeof(value));
    return value;
}

struct Fixture {
    const Word* vtable;
    const Request* request;
    Response* response;
    std::array<Word, MaxContacts> flags;
    Word alpha;
    bool valid;
};

static void capture(Fpu& fp, Word& mxcsr) {
    auto* image = fp.data();
    auto* csr = &mxcsr;
    __asm {
        mov eax, image
        fnsave [eax]
        frstor [eax]
        mov eax, csr
        stmxcsr [eax]
    }
    // FNSAVE instruction/data pointers and reserved words are process-local.
    for (unsigned offset : {2, 6, 10}) fp[offset] = fp[offset + 1] = 0;
    std::memset(fp.data() + 12, 0, 16);
}

static void event(Fixture* receiver, Word kind, std::array<Word, 4> args) {
    auto& result = *receiver->response;
    if (result.event_count >= result.events.size()) {
        receiver->valid = false;
        return;
    }
    auto& output = result.events[result.event_count++];
    output.kind = kind;
    output.args = args;
    capture(output.fp, output.mxcsr);
}

static Word __stdcall node_matrix(Fixture* receiver, Word node, Word mode, const Word** out) {
    event(receiver, 1, {node, mode, out != nullptr, 0});
    if (node >= MaxContacts || mode != 0 || !out) {
        receiver->valid = false;
        return 0;
    }
    *out = receiver->request->matrices[node].data();
    return MaxContacts;
}

static Word __stdcall read_flags(Fixture* receiver, Word node) {
    event(receiver, 2, {node, 0, 0, 0});
    if (node >= MaxContacts) {
        receiver->valid = false;
        return 0;
    }
    return receiver->flags[node];
}

static Word __stdcall write_flags(Fixture* receiver, Word node, Word mode, Word mask) {
    event(receiver, 3, {node, mode, mask, 0});
    if (node >= MaxContacts) {
        receiver->valid = false;
        return 0;
    }
    if (mode & 1) receiver->flags[node] &= ~mask;
    else receiver->flags[node] |= mask;
    return MaxContacts;
}

static void __stdcall sample(Fixture* receiver, Word alpha, Word weight) {
    event(receiver, 4, {alpha, weight, 0, 0});
    receiver->alpha = alpha;
}

static void __stdcall endpoints(Fixture* receiver, const Word* first, const Word* second) {
    if (!first || !second) {
        receiver->valid = false;
        return;
    }
    event(receiver, 5, {first[0], first[1], second[0], second[1]});
}

static void __stdcall pivot(Fixture* receiver, Word selector, Vec* result) {
    event(receiver, 6, {selector, result != nullptr, 0, 0});
    if (selector != 0 || !result) {
        receiver->valid = false;
        return;
    }
    *result = receiver->request->pivots[receiver->alpha == 0x3f800000];
}

using Target = void (__fastcall*)(BYTE*);

// Seed our own outgoing stack reserve, so copied unwritten local words are
// reproducible. The target is entered through its actual fastcall ABI.
static __declspec(naked) void __cdecl invoke(Target, BYTE*) {
    __asm {
        push edi
        mov eax, [esp+8]
        mov ecx, [esp+12]
        sub esp, 0e0h
        mov edi, esp
        push ecx
        push eax
        mov ecx, 56
        mov eax, 06e629529h
        cld
        rep stosd
        pop eax
        pop ecx
        add esp, 0e0h
        call eax
        pop edi
        ret
    }
}

static bool run(BYTE* control, const Request& input, Response& out) {
    if (input.states > MaxStates || input.physical_states > input.states ||
        input.contacts > MaxContacts || input.capacity > 4 || input.capacity == 1) return false;
    if ((input.fp[0] & 0x3f) != 0x3f || (input.mxcsr & 0x1f80) != 0x1f80 ||
        (input.mxcsr & 0xffff0000) != 0) return false;
    for (unsigned i = 0; i < MaxContacts; ++i) {
        if (input.point[i].node >= MaxContacts || input.point[i].authored_node_08 >= MaxContacts) return false;
        for (const auto& state : input.state) {
            if (state.contacts[i][0] >= MaxContacts) return false;
        }
    }
    const Word* original_table = *reinterpret_cast<const Word**>(control + 0x3b0a8);
    if (!original_table || !original_table[6] || !original_table[7]) return false;
    std::array<Word, 33> table{};
    table[0x10 / 4] = reinterpret_cast<Word>(node_matrix);
    table[0x1c / 4] = reinterpret_cast<Word>(read_flags);
    table[0x20 / 4] = reinterpret_cast<Word>(write_flags);
    table[0x64 / 4] = reinterpret_cast<Word>(sample);
    table[0x68 / 4] = reinterpret_cast<Word>(endpoints);
    table[0x80 / 4] = reinterpret_cast<Word>(pivot);
    Fixture fixture{table.data(), &input, &out, input.flags, 0, true};

    std::array<BYTE, 0x670> owner{};
    std::array<std::array<BYTE, 0xa0>, MaxStates> states{};
    auto contacts = input.state;
    for (unsigned i = 0; i < contacts.size(); ++i) {
        auto* state = i == MaxStates ? owner.data() + 0x3ac : states[i].data();
        put(state, 0x0c, contacts[i].endpoints);
        put(state, 0x9c, contacts[i].contacts.data());
    }
    std::array<std::array<Word, 9>, MaxContacts> points{};
    std::array<std::array<Word, 3>, MaxContacts> links{};
    for (unsigned i = 0; i < MaxContacts; ++i) {
        const auto& point = input.point[i];
        points[i] = {0, point.node, point.authored_node_08,
                     point.position[0], point.position[1], point.position[2],
                     point.direction[0], point.direction[1], point.direction[2]};
        links[i][0] = reinterpret_cast<Word>(points[i].data());
        links[i][2] = point.node;
    }
    put(owner.data(), 0x20, &fixture);
    put(owner.data(), 0x58, links.data());
    put(owner.data(), 0x5c, Word{MaxContacts});
    put(owner.data(), 0x388, input.states);
    put(owner.data(), 0x38c, input.contacts);
    put(owner.data(), 0x394, input.physical_states);
    put(owner.data(), 0x39c, states.data());
    put(owner.data(), 0x53c, input.scale);

    using Allocate = void* (__cdecl*)(size_t);
    using Release = void (__cdecl*)(void*);
    const auto allocate = reinterpret_cast<Allocate>(control + 0x32ded);
    const auto release = reinterpret_cast<Release>(control + 0x32de2);
    if (input.capacity != 0) {
        const auto bytes = input.capacity * sizeof(Reference);
        void* storage = allocate(bytes);
        if (!storage) return false;
        std::memset(storage, 0xb7, bytes);
        put(owner.data(), 0xc4, storage);
        put(owner.data(), 0xcc, input.capacity);
    }
    const auto* fp = input.fp.data();
    const auto* mxcsr = &input.mxcsr;
    __asm {
        mov eax, fp
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
    }
    invoke(reinterpret_cast<Target>(control + 0x19df0), owner.data());
    capture(out.fp, out.mxcsr);
    __asm fninit
    __asm {
        push 01f80h
        ldmxcsr [esp]
        add esp, 4
    }

    out.defaults = get<std::array<Word, 5>>(owner.data(), 0xa4);
    Word* storage = get<Word*>(owner.data(), 0xc4);
    out.count = get<Word>(owner.data(), 0xc8);
    out.capacity = get<Word>(owner.data(), 0xcc);
    bool valid = fixture.valid && out.count == input.contacts && out.count <= out.capacity && out.capacity <= 4;
    if (valid && out.count != 0) {
        if (!storage) valid = false;
        else std::memcpy(out.refs.data(), storage, out.count * sizeof(Reference));
    }
    if (storage) release(storage);
    for (unsigned i = 0; i < contacts.size(); ++i) {
        const auto* state = i == MaxStates ? owner.data() + 0x3ac : states[i].data();
        out.samples[i] = get<std::array<Word, 14>>(state, 0x58);
        out.contacts[i] = contacts[i].contacts;
    }
    out.flags = fixture.flags;
    return valid;
}
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE mesh = load_gog_animesh_image(argv[1]);
    auto* control = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!mesh || !control) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    Request input{};
    for (;;) {
        const size_t bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (!bytes) return std::ferror(stdin) ? 5 : 0;
        if (bytes != sizeof(input)) return 5;
        Response result{};
        if (!run(control, input, result)) return 6;
        const Word returned = 0;
        if (std::fwrite(&returned, 1, sizeof(returned), stdout) != sizeof(returned) ||
            std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 7;
    }
}
