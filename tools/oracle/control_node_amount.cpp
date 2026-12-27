// Build as x86 with MSVC. Pass the GOG directory. Fixed-size packets use stdin/stdout.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Registers = std::array<std::array<BYTE, 10>, 8>;
struct Row { Word amount, processed, accumulated, ratio, stage, count, flags, maximum, node_ratio; };
struct Input {
    Word ordinal, delta, accumulate, aggregate, dirty, selector, flags, class_id;
    Word clock, offset, scheduled, suppress, target, mode, max_replace, pub_replace;
    Word schedule_replace, outer_stage, sw, tw, error;
    Registers registers;
    std::array<Row, 2> rows;
};
struct Event { Word mark, a, b, c; };
struct OutputRow { Word amount, processed, accumulated, ratio, stage, flags, node_stage, node_ratio; };
struct Output {
    Word aggregate, dirty, selector, scheduled, error, sw, tw, event_count, reserved;
    std::array<Event, 32> events;
    std::array<OutputRow, 2> rows;
    Registers registers;
};
static_assert(sizeof(Input) == 236 && sizeof(Output) == 692);
struct X87Image { Word cw, sw, tw, pointers[4]; Registers registers; };
static_assert(sizeof(X87Image) == 108);
using Provider = std::array<Word, 0x2c / 4>;
using Node = std::array<Word, 0x130 / 4>;
using SetNode = Word (__stdcall*)(Word*, Word, Word, Word);
using SetStage = Word (__stdcall*)(Word*, Word, Word);
static SetNode native_ratio;
static SetStage native_stage;
struct Fixture {
    const Input& input;
    Output& out;
    std::array<Word, 0x668 / 4> owner{};
    std::array<Provider, 2> providers{};
    void event(Word mark, Word a = 0, Word b = 0, Word c = 0) {
        if (out.event_count == out.events.size()) std::abort();
        out.events[out.event_count++] = {mark, a, b, c};
    }
};
static Fixture* current;

static Word __fastcall maximum(Word* self, Word ordinal, Word selector, Word* out) {
    if (self != current->owner.data() + 1 || ordinal >= 2 || selector != 3) std::abort();
    auto& row = current->providers[ordinal];
    current->event(0x10f82, ordinal, row[0x08 / 4]);
    if (current->input.mode & 1) row[0x08 / 4] = current->input.max_replace;
    *out = current->input.rows[ordinal].maximum;
    return 1;
}

static Word __stdcall publish(Word* mesh, Word ordinal, Word selector, Word ratio) {
    if (ordinal >= 2 || selector != 0x200) std::abort();
    current->event(0x11056, ordinal, ratio);
    const Word result = native_ratio(mesh, ordinal, selector, ratio);
    if (current->input.mode & 2) current->providers[ordinal][0x08 / 4] = current->input.pub_replace;
    return result;
}

static Word __stdcall set_stage(Word* mesh, Word ordinal, Word stage) {
    if (ordinal >= 2) std::abort();
    current->event(0x58100000 | stage);
    return native_stage(mesh, ordinal, stage);
}

static Word __fastcall schedule(Word* self, Word selector, const Word* payload) {
    if (!self || selector != 0x15 || payload[0] != 7 || payload[1] != 0) std::abort();
    current->event(0x110ee, current->owner[0x550 / 4], current->owner[0x59c / 4]);
    if (current->input.mode & 4) current->owner[0x590 / 4] = current->input.schedule_replace;
    return 1;
}

struct Listener { Word* vtable; Word id; };
static Word __stdcall listener_id(Listener* listener) {
    current->event(0x40000000 | listener->id);
    return Word(listener->id != 0);
}
static Word __fastcall listener_query(Listener* listener, Word selector, Listener** out) {
    if (selector != 0x16) std::abort();
    current->event(0x16000000 | listener->id);
    if (listener->id == 1) return 0;
    *out = listener;
    return 1;
}
static void __stdcall listener_release(Listener* listener) {
    current->event(0x1c000000 | listener->id);
}
static Word __stdcall scene_list(Word*, Word*** out) {
    static std::array<Word, 17> listener_vtable{};
    static std::array<Listener, 4> listeners{};
    static std::array<Word*, 4> pointers{};
    listener_vtable[0] = reinterpret_cast<Word>(&listener_query);
    listener_vtable[0x1c / 4] = reinterpret_cast<Word>(&listener_release);
    listener_vtable[0x40 / 4] = reinterpret_cast<Word>(&listener_id);
    for (Word i = 0; i < 4; ++i) {
        listeners[i] = {listener_vtable.data(), i};
        pointers[i] = reinterpret_cast<Word*>(&listeners[i]);
    }
    current->event(0x11af0000);
    *out = pointers.data();
    return 4;
}

static bool run(const BYTE* control, const Input& input, Output& out) {
    if (input.ordinal >= 2 || input.sw > 0xffff || input.tw > 0xffff) return false;
    for (const auto& row : input.rows)
        if (!row.count || row.count > 32 || row.stage > row.count || !(row.flags & 2) ||
            (row.flags & 0x1c0) || row.maximum == 0) return false;
    Fixture fixture{input, out};
    current = &fixture;
    auto& owner = fixture.owner;
    std::array<Word, 0x200 / 4> mesh{};
    std::array<Node, 2> nodes{};
    std::array<Word, 4> owner_vtable{};
    std::array<Word, 18> mesh_vtable{};
    std::array<Word, 7> scene_vtable{};
    std::array<Word, 4> schedule_vtable{};
    std::array<Word, 1> scene{}, target{};
    owner_vtable[3] = reinterpret_cast<Word>(&maximum);
    mesh_vtable[0x34 / 4] = reinterpret_cast<Word>(&publish);
    mesh_vtable[0x44 / 4] = reinterpret_cast<Word>(&set_stage);
    scene_vtable[0x18 / 4] = reinterpret_cast<Word>(&scene_list);
    schedule_vtable[0x08 / 4] = reinterpret_cast<Word>(&schedule);
    scene[0] = reinterpret_cast<Word>(scene_vtable.data());
    target[0] = reinterpret_cast<Word>(schedule_vtable.data());
    mesh[0] = reinterpret_cast<Word>(mesh_vtable.data());
    mesh[0x1a8 / 4] = reinterpret_cast<Word>(nodes.data());
    mesh[0x1ac / 4] = 2;
    owner[0x04 / 4] = reinterpret_cast<Word>(owner_vtable.data());
    owner[0x1c / 4] = reinterpret_cast<Word>(scene.data());
    owner[0x20 / 4] = reinterpret_cast<Word>(mesh.data());
    owner[0x34 / 4] = input.target ? reinterpret_cast<Word>(target.data()) : 0;
    owner[0x50 / 4] = input.class_id;
    owner[0xe4 / 4] = input.offset;
    owner[0x104 / 4] = input.flags;
    owner[0x4b8 / 4] = input.clock;
    owner[0x550 / 4] = input.selector;
    owner[0x55c / 4] = reinterpret_cast<Word>(fixture.providers.data());
    owner[0x560 / 4] = 2;
    owner[0x590 / 4] = input.aggregate;
    reinterpret_cast<BYTE*>(owner.data())[0x598] = BYTE(input.dirty);
    owner[0x59c / 4] = input.scheduled;
    reinterpret_cast<BYTE*>(owner.data())[0x618] = BYTE(input.suppress);
    for (Word i = 0; i < 2; ++i) {
        const auto& in = input.rows[i];
        auto& p = fixture.providers[i];
        p[1] = 0xffffffff;
        p[2] = in.amount; p[3] = in.processed; p[4] = in.accumulated; p[5] = in.ratio;
        p[6] = in.stage; p[7] = in.count; p[9] = 0xffffffff; p[10] = in.flags;
        nodes[i][0x1c / 4] = in.stage < in.count ? in.stage : in.count - 1;
        nodes[i][0x124 / 4] = in.node_ratio;
    }
    const auto before = X87Image{0x007f, input.sw, input.tw, {}, input.registers};
    X87Image after{};
    auto& crt_errno = *reinterpret_cast<Word*>(const_cast<BYTE*>(control) + 0x4957c);
    const Word saved_errno = crt_errno;
    crt_errno = input.error;
    alignas(16) BYTE saved[512];
    const BYTE* entry = control + 0x10f30;
    const BYTE* stage = control + 0x11220;
    Word* address = owner.data();
    const Word ordinal = input.ordinal, delta = input.delta, accumulate = input.accumulate;
    const Word outer = input.outer_stage;
    __asm {
        fxsave saved
        lea eax, before
        frstor [eax]
        push accumulate
        push delta
        push ordinal
        mov ecx, address
        call entry
        cmp outer, 0
        je finished
        mov eax, address
        cmp byte ptr [eax+598h], 0
        je finished
        push 1
        push ordinal
        mov ecx, address
        call stage
    finished:
        lea eax, after
        fnsave [eax]
        fxrstor saved
    }
    out.error = crt_errno;
    crt_errno = saved_errno;
    out.sw = after.sw & 0xffff; out.tw = after.tw & 0xffff; out.registers = after.registers;
    out.aggregate = owner[0x590 / 4]; out.dirty = reinterpret_cast<BYTE*>(owner.data())[0x598];
    out.selector = owner[0x550 / 4]; out.scheduled = owner[0x59c / 4];
    for (Word i = 0; i < 2; ++i) {
        const auto& p = fixture.providers[i];
        out.rows[i] = {p[2], p[3], p[4], p[5], p[6], p[10],
                       nodes[i][0x1c / 4], nodes[i][0x124 / 4]};
    }
    current = nullptr;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto dll = std::filesystem::path(argv[1]) / L"AniMesh.dll";
    const auto ani = reinterpret_cast<const BYTE*>(load_gog_animesh_image(dll.c_str()));
    const auto control = reinterpret_cast<const BYTE*>(GetModuleHandleW(L"Control.dll"));
    if (!ani || !control) return 3;
    native_ratio = reinterpret_cast<SetNode>(ani + 0x5750);
    native_stage = reinterpret_cast<SetStage>(ani + 0x5810);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        Input input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(control, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}
