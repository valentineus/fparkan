#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

// Direct and derived Control.dll phase oracle with controlled providers.
using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Quat = std::array<Word, 4>;
using Matrix = std::array<Word, 16>;
using Registers = std::array<BYTE, 80>;
static_assert(sizeof(void*) == 4);

template<class T>
static void store(BYTE* base, unsigned offset, const T& value) {
    std::memcpy(base + offset, &value, sizeof(value));
}

template<class T>
static T load(const BYTE* base, unsigned offset) {
    T value;
    std::memcpy(&value, base + offset, sizeof(value));
    return value;
}

struct PoseRequest {
    Word flags, alpha, weight, cell, mxcsr;
    uint16_t status, tags;
    Registers registers;
    Quat relative, previous, current;
    Matrix prior, base, published;
    Vec old_pivot, new_pivot, scene_pivot;
};

struct Request {
    Word clock, start, duration, old_weight, new_weight, options;
    Word flag65c, flag35d, device_flags, divisor, selector, old_rate, old_phase;
    Word phase_base, phase_scale;
    Vec last_offset, cached_delta;
    PoseRequest pose;
};

struct Event {
    Word kind, alpha, weight, cell, mxcsr;
    uint16_t status, tags;
};

struct Response {
    Matrix pose, submitted;
    Word rate, device_phase, cell, mxcsr;
    uint16_t control, status, tags, calls;
    Registers registers;
    std::array<Event, 3> events;
    Word eax_kind, eax_al;
};

static_assert(sizeof(PoseRequest) == 380);
static_assert(sizeof(Request) == 464);
static_assert(sizeof(Event) == 24);
static_assert(sizeof(Response) == 312);

struct Provider { const Word* vtable; };
static Provider provider, scene;
static Provider world;
static std::array<Word, 33> provider_table;
static std::array<Word, 8> scene_table;
alignas(16) static std::array<BYTE, 0x700> owner;
static const Request* request;
static Response* response;
static BYTE* ngi;
static bool callbacks_valid;

static Event& record_event(Word kind) {
    std::array<BYTE, 28> env;
    Word csr;
    __asm { fnstenv env }
    __asm { fldenv env }
    __asm { stmxcsr csr }
    if (response->calls >= response->events.size()) {
        callbacks_valid = false;
        return response->events.back();
    }
    auto& event = response->events[response->calls++];
    event.kind = kind;
    event.status = load<uint16_t>(env.data(), 4);
    event.tags = load<uint16_t>(env.data(), 8);
    event.cell = load<Word>(ngi, 0x3722c);
    event.mxcsr = csr;
    return event;
}

static void __stdcall sample_pose(const Provider* self, Word alpha, Word weight) {
    if (self != &provider || !(request->options & 1)) callbacks_valid = false;
    auto& event = record_event(1);
    event.alpha = alpha;
    event.weight = weight;
}

static void __stdcall query_pivot(const Provider* self, Word selector, Vec* output) {
    if (self != &provider || selector != 0 || !output || *output != Vec{}) callbacks_valid = false;
    record_event(2);
    if (output) *output = request->pose.scene_pivot;
}

static void __stdcall submit_scene(const Provider* self, Word selector, const Matrix* matrix) {
    if (self != &scene || selector != 2 ||
        matrix != reinterpret_cast<const Matrix*>(owner.data() + 0x2e4)) {
        callbacks_valid = false;
        return;
    }
    record_event(3);
    response->submitted = *matrix;
}

static Word __declspec(noinline) call_phase(
    const BYTE* entry, BYTE* self, Word argument, Word selector,
    const BYTE* initial, BYTE* final, Word* csr
) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word result;
    __asm {
        mov eax, context
        fxsave [eax]
        mov edx, initial
        frstor [edx]
        mov edx, csr
        ldmxcsr [edx]
        push argument
        mov edx, selector
        mov ecx, self
        call entry
        mov result, eax
        mov edx, final
        fnsave [edx]
        mov edx, csr
        stmxcsr [edx]
        mov eax, context
        fxrstor [eax]
    }
    return result;
}

static bool run(const BYTE* control, BYTE* world_image, const Request& in, Response& out) {
    if (in.selector >= 4 || ((in.pose.mxcsr & ~0x3f) != 0x1f80 &&
                             (in.pose.mxcsr & ~0x3f) != 0x9f80)) return false;
    // The composed fixture selects a real World3D clock value. The captured
    // binary32 time must round to that value under the native 0x007f word.
    if (in.options & 8) {
        const bool tick_two = (in.options & 16) != 0;
        if (tick_two ? (in.clock != 0x3fc00000 && in.clock != 0x40200000)
                     : (in.clock != 0x3e800000 && in.clock != 0x3e800001 && in.clock != 0x80000000))
            return false;
    }
    const auto& p = in.pose;
    owner.fill(0xa5);
    auto* base = owner.data();
    alignas(16) std::array<BYTE, 0x110> device;
    std::array<Word, 3> orientation{0, 0, in.device_flags};
    std::array<std::array<Word, 8>, 4> descriptors{};
    std::array<std::array<Word, 5>, 4> rows{};
    for (Word i = 0; i < rows.size(); ++i) {
        rows[i][0] = reinterpret_cast<Word>(descriptors[i].data());
    }
    descriptors[in.selector][7] = in.divisor;
    const std::array<Word, 2> holder{0, reinterpret_cast<Word>(rows.data())};
    device.fill(0x5a);
    store(device.data(), 0x1c, &in.selector);
    store(device.data(), 0x28, holder.data());
    store(device.data(), 0x48, orientation.data());
    store(device.data(), 0x9c, in.old_phase);
    store(device.data(), 0xe8, in.old_rate);
    auto expected_device = device;
    store(base, 0x1c, &scene);
    store(base, 0x20, in.options & 1 ? &provider : nullptr);
    store(base, 0x38, in.options & 2 ? &scene : nullptr);
    if (in.options & 8) {
        store(base, 0, control + 0x3d298);
        store(base, 0x40, &world);
        store(base, 0xe0, BYTE{1});
        store(base, 0xe4, in.clock);
    }
    store(base, 0xd8, in.start);
    store(base, 0xf0, in.duration);
    store(base, 0xf4, in.old_weight);
    store(base, 0xf8, in.new_weight);
    store(base, 0x104, p.flags);
    store(base, 0x168, p.old_pivot);
    store(base, 0x184, p.new_pivot);
    store(base, 0x1b4, &provider);
    store(base, 0x1b8, base);
    store(base, 0x1ec, in.phase_base);
    store(base, 0x1f0, in.phase_scale);
    store(base, 0x20c, p.relative);
    store(base, 0x234, p.previous);
    store(base, 0x244, p.current);
    store(base, 0x264, p.prior);
    store(base, 0x2a4, p.base);
    store(base, 0x2e4, p.published);
    store(base, 0x330, in.last_offset);
    store(base, 0x33c, in.cached_delta);
    store(base, 0x35d, static_cast<BYTE>(in.flag35d));
    store(base, 0x5c8, in.options & 4 ? device.data() : nullptr);
    store(base, 0x65c, static_cast<BYTE>(in.flag65c));
    auto expected_owner = owner;
    request = &in;
    response = &out;
    callbacks_valid = true;
    std::array<BYTE, 108> fp_in{}, fp_out{};
    store(fp_in.data(), 0, uint16_t{0x7f});
    store(fp_in.data(), 4, p.status);
    store(fp_in.data(), 8, p.tags);
    store(fp_in.data(), 28, p.registers);
    out.mxcsr = p.mxcsr;
    store(ngi, 0x3722c, p.cell);
    Word kind = 5;
    const bool composed = (in.options & 8) != 0;
    const Word previous_world_time = load<Word>(world_image, 0x32a38);
    if (composed) store(world_image, 0x32a38, Word{(in.options & 16) ? 2u : 0u});
    const auto* entry = composed
        ? load<const BYTE*>(load<const BYTE*>(base, 0), 8)
        : control + 0x59a0;
    const Word eax = call_phase(entry, base,
        composed ? reinterpret_cast<Word>(&kind) : in.clock, composed ? 0x15 : 0,
        fp_in.data(), fp_out.data(), &out.mxcsr);
    if (composed) store(world_image, 0x32a38, previous_world_time);
    if ((in.options & 6) == 6) {
        const BYTE al = static_cast<BYTE>(in.flag65c)
            ? static_cast<BYTE>(in.flag35d) : 0;
        const Word expected = (reinterpret_cast<Word>(rows.data()) & 0xffffff00) | al;
        if (eax != expected) return false;
        out.eax_kind = 1;
        out.eax_al = al;
    } else if (eax != (in.options & 2 ? reinterpret_cast<Word>(&scene) : 0)) {
        return false;
    }
    out.pose = load<Matrix>(base, 0x2e4);
    out.rate = load<Word>(device.data(), 0xe8);
    out.device_phase = load<Word>(device.data(), 0x9c);
    out.cell = load<Word>(ngi, 0x3722c);
    out.control = load<uint16_t>(fp_out.data(), 0);
    out.status = load<uint16_t>(fp_out.data(), 4);
    out.tags = load<uint16_t>(fp_out.data(), 8);
    out.registers = load<Registers>(fp_out.data(), 28);
    store(expected_owner.data(), 0x2e4, out.pose);
    if ((in.options & 6) == 6) {
        store(expected_device.data(), 0xe8, out.rate);
        if (static_cast<BYTE>(in.flag65c) && !static_cast<BYTE>(in.flag35d)) {
            store(expected_device.data(), 0x9c, out.device_phase);
        }
    }
    return callbacks_valid && out.submitted == out.pose && owner == expected_owner &&
           device == expected_device;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const auto control = reinterpret_cast<const BYTE*>(
        load_gog_camera_image(argv[1], GogCameraImage::control));
    ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    auto* world_image = reinterpret_cast<BYTE*>(GetModuleHandleW(L"World3D.dll"));
    if (!control || !ngi || !world_image) return 3;
    if (load<Word>(control, 0x3d298 + 8) != reinterpret_cast<Word>(control + 0x314f0))
        return 4;
    if (load<Word>(world_image, 0x20a18 + 0x38) != reinterpret_cast<Word>(world_image + 0x7a30))
        return 4;
    const auto table = load<const BYTE*>(control, 0x3b0a8);
    if (!table) return 4;
    struct Slot { unsigned offset; Word rva; };
    constexpr Slot slots[] = {{0x10, 0x1c540}, {0x1c, 0x240a0},
                              {0x3c, 0x17d70}, {0x44, 0x15d80}};
    for (const auto slot : slots)
        if (load<Word>(table, slot.offset) != reinterpret_cast<Word>(ngi) + slot.rva) return 4;
    provider_table[0x64 / 4] = reinterpret_cast<Word>(&sample_pose);
    provider_table[0x80 / 4] = reinterpret_cast<Word>(&query_pivot);
    scene_table[0x1c / 4] = reinterpret_cast<Word>(&submit_scene);
    provider.vtable = provider_table.data();
    scene.vtable = scene_table.data();
    world.vtable = reinterpret_cast<const Word*>(world_image + 0x20a18);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 5;
    Request input;
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (count == 0 && std::feof(stdin)) break;
        if (count != sizeof(input)) return 6;
        Response out{};
        if (!run(control, world_image, input, out)) return 7;
        if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
