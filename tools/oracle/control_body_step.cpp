// Control.dll 0x5370, 0x62e0 and 0x1af0. Build with x86 MSVC.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\control_body_step.cpp /Fo:target\oracle\control-body-step.obj /Fe:target\oracle\control-body-step.exe /link /INCREMENTAL:NO
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Vec = std::array<Word, 3>;
using Profile = std::array<Word, 27>;
using Fpu = std::array<BYTE, 108>;
using Owner = std::array<BYTE, 0x670>;
static_assert(sizeof(void*) == 4);

template<class T>
static void put(BYTE* base, unsigned offset, const T& value) {
    std::memcpy(base + offset, &value, sizeof(value));
}

template<class T>
static T get(const BYTE* base, unsigned offset) {
    T value;
    std::memcpy(&value, base + offset, sizeof(value));
    return value;
}

struct Request {
    Owner owner;
    Profile base, active;
    Vec rng;
    Word mxcsr, cell, errno_word;
    Fpu fp;
    Vec pivot;
    Word selector, device_flags, divisor, rate, phase, scalar, alignment;
};
struct Event {
    Word kind;
    std::array<Word, 16> args;
    Word mxcsr, cell, errno_word;
    Fpu fp;
};
struct Response {
    Owner owner;
    Vec rng;
    Word mxcsr, cell, errno_word;
    Fpu fp;
    Word rate, phase, calls;
    std::array<Event, 6> events;
};
struct LeafRequest { Word leaf; Vec vector; Word mxcsr; Fpu fp; };
struct LeafResponse { Vec vector; Word mxcsr; Fpu fp; };
static_assert(sizeof(Request) == 2036);
static_assert(sizeof(Event) == 188);
static_assert(sizeof(Response) == 2920);
static_assert(sizeof(LeafRequest) == 128);
static_assert(sizeof(LeafResponse) == 124);

struct Provider { const Word* table; };
static Provider mesh, pivot_provider, scene, scalar_provider;
static std::array<Word, 33> mesh_table, pivot_table;
static std::array<Word, 8> scene_table;
static std::array<Word, 5> scalar_table;
static const Request* request;
static Response* response;
static BYTE* owner;
static BYTE* control_image;
static BYTE* ngi;
static bool valid;

// FNSAVE resets the x87, so immediately restore the captured image.
// Instruction/data pointers and reserved words are process-local.
static void save_fp(BYTE* fp, Word* mxcsr) {
    __asm {
        mov eax, fp
        fnsave [eax]
        frstor [eax]
        mov eax, mxcsr
        stmxcsr [eax]
    }
}
static void normalize_fp(Fpu& fp) {
    for (const auto offset : {2, 6, 10}) {
        fp[offset] = 0;
        fp[offset + 1] = 0;
    }
    std::memset(fp.data() + 12, 0, 16);
}
static Event& event(Word kind) {
    if (response->calls >= response->events.size()) {
        valid = false;
        return response->events.back();
    }
    auto& e = response->events[response->calls++];
    e.kind = kind;
    auto* fp = e.fp.data();
    auto* csr = &e.mxcsr;
    save_fp(fp, csr);
    normalize_fp(e.fp);
    e.cell = get<Word>(ngi, 0x3722c);
    e.errno_word = get<Word>(control_image, 0x4957c);
    return e;
}
static void __declspec(noinline) __stdcall mesh_sample(Provider* self, Word alpha, Word weight) {
    if (self != &mesh) valid = false;
    auto& e = event(1);
    e.args[0] = alpha;
    e.args[1] = weight;
}
static void __declspec(noinline) __stdcall mesh_rotation(Provider* self, const Word* first,
                                                         const Word* second) {
    if (self != &mesh || first != reinterpret_cast<const Word*>(owner + 0x10c) ||
        second != reinterpret_cast<const Word*>(owner + 0x114)) valid = false;
    auto& e = event(5);
    if (first && second) {
        std::memcpy(e.args.data(), first, 8);
        std::memcpy(e.args.data() + 2, second, 8);
    }
}
static void __declspec(noinline) __stdcall query_pivot(Provider* self, Word selector, Vec* output) {
    if (self != &pivot_provider || selector != 0 || !output || *output != Vec{}) valid = false;
    auto& e = event(2);
    e.args[0] = selector;
    if (output) {
        std::memcpy(e.args.data() + 1, output->data(), sizeof(Vec));
        *output = request->pivot;
    }
}
static void __declspec(noinline) __stdcall submit_scene(Provider* self, Word selector,
                                                        const std::array<Word, 16>* matrix) {
    if (self != &scene || selector != 2 ||
        matrix != reinterpret_cast<const std::array<Word, 16>*>(owner + 0x2e4)) valid = false;
    auto& e = event(3 | (selector << 16));
    if (matrix) e.args = *matrix;
}
static void __declspec(noinline) __stdcall scalar_call(Provider* self, const Word** output) {
    if (self != &scalar_provider || !output) valid = false;
    auto& e = event(4);
    const auto velocity = get<Vec>(owner, 0x1c8);
    const auto delta = get<Vec>(owner, 0x324);
    std::memcpy(e.args.data(), velocity.data(), sizeof(Vec));
    std::memcpy(e.args.data() + 3, delta.data(), sizeof(Vec));
    if (output) *output = &request->scalar;
}

#pragma optimize("y", off)
static void __declspec(noinline) invoke_step(const BYTE* entry, BYTE* self, Word alignment,
                                              const BYTE* fp_in, BYTE* fp_out, Word* csr) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word original_sp;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, csr
        ldmxcsr [eax]
        mov original_sp, esp
        and esp, 0fffffff0h
        mov eax, alignment
        test eax, 10h
        jz ready
        sub esp, 4
    ready:
        mov ecx, self
        call entry
        mov esp, original_sp
        mov edx, fp_out
        fnsave [edx]
        mov edx, csr
        stmxcsr [edx]
        mov edx, context
        fxrstor [edx]
    }
}

static void __declspec(noinline) invoke_leaf(const BYTE* entry, Word leaf, const Vec* input,
                                             Vec* output, const BYTE* fp_in, BYTE* fp_out, Word* csr) {
    alignas(16) BYTE host[512];
    auto* context = host;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        mov eax, csr
        ldmxcsr [eax]
        mov eax, leaf
        cmp eax, 62e0h
        jne maximum
        mov ecx, output
        mov edx, input
        call entry
        jmp finished
    maximum:
        mov ecx, input
        call entry
    finished:
        mov edx, fp_out
        fnsave [edx]
        mov edx, csr
        stmxcsr [edx]
        mov edx, context
        fxrstor [edx]
    }
}
#pragma optimize("", on)

static bool run(const Request& in, Response& out) {
    if ((in.alignment & ~0x1cu) || in.selector >= 4 ||
        (in.mxcsr & ~0x3fu) != 0x1f80u ||
        (get<uint16_t>(in.fp.data(), 0) & 0x003fu) != 0x003fu) return false;
    alignas(16) std::array<BYTE, 0x680> storage{};
    owner = storage.data() + (in.alignment & 0x0c);
    std::memcpy(owner, in.owner.data(), sizeof(Owner));
    const bool has_mesh = get<Word>(owner, 0x20) != 0;
    const bool has_device_link = get<Word>(owner, 0x38) != 0;
    const bool has_device = get<Word>(owner, 0x5c8) != 0;
    const bool has_scalar = get<Word>(owner, 0x44) != 0;
    if (in.active[21] == 3 && !has_scalar && !(get<Word>(owner, 0x104) & 0x100000))
        return false;
    alignas(16) std::array<BYTE, 0x110> device{};
    Word selector = in.selector;
    std::array<Word, 3> orientation{0, 0, in.device_flags};
    std::array<std::array<Word, 8>, 4> descriptors{};
    std::array<std::array<Word, 5>, 4> rows{};
    for (unsigned i = 0; i < rows.size(); ++i)
        rows[i][0] = reinterpret_cast<Word>(descriptors[i].data());
    descriptors[selector][7] = in.divisor;
    const std::array<Word, 2> holder{0, reinterpret_cast<Word>(rows.data())};
    put(device.data(), 0x1c, &selector);
    put(device.data(), 0x28, holder.data());
    put(device.data(), 0x48, orientation.data());
    put(device.data(), 0x9c, in.phase);
    put(device.data(), 0xe8, in.rate);
    put(owner, 0x1c, &scene);
    put(owner, 0x20, has_mesh ? &mesh : nullptr);
    put(owner, 0x38, has_device_link ? &scene : nullptr);
    put(owner, 0x44, has_scalar ? &scalar_provider : nullptr);
    put(owner, 0x1b4, &pivot_provider);
    put(owner, 0x1b8, owner);
    put(owner, 0x360, in.base.data());
    put(owner, 0x364, in.active.data());
    put(owner, 0x5c8, has_device ? device.data() : nullptr);
    auto expected = storage;
    auto expected_device = device;
    const auto base_before = in.base;
    const auto active_before = in.active;
    const auto old_rng = get<Vec>(control_image, 0x42230);
    const auto old_errno = get<Word>(control_image, 0x4957c);
    const auto old_cell = get<Word>(ngi, 0x3722c);
    put(control_image, 0x42230, in.rng);
    put(control_image, 0x4957c, in.errno_word);
    put(ngi, 0x3722c, in.cell);
    request = &in;
    response = &out;
    valid = true;
    out.mxcsr = in.mxcsr;
    invoke_step(control_image + 0x5370, owner, in.alignment, in.fp.data(), out.fp.data(), &out.mxcsr);
    normalize_fp(out.fp);
    out.rng = get<Vec>(control_image, 0x42230);
    out.errno_word = get<Word>(control_image, 0x4957c);
    out.cell = get<Word>(ngi, 0x3722c);
    out.rate = get<Word>(device.data(), 0xe8);
    out.phase = get<Word>(device.data(), 0x9c);
    put(expected_device.data(), 0xe8, out.rate);
    put(expected_device.data(), 0x9c, out.phase);
    if (device != expected_device || in.base != base_before || in.active != active_before) valid = false;
    put(control_image, 0x42230, old_rng);
    put(control_image, 0x4957c, old_errno);
    put(ngi, 0x3722c, old_cell);
    std::memcpy(out.owner.data(), owner, sizeof(Owner));
    // Pointer fields must retain their installed values.
    for (const unsigned offset : {0x1cu, 0x20u, 0x38u, 0x44u, 0x1b4u, 0x1b8u,
                                  0x360u, 0x364u, 0x5c8u}) {
        if (get<Word>(owner, offset) != get<Word>(expected.data() + (in.alignment & 0x0c), offset))
            valid = false;
        put(out.owner.data(), offset, get<Word>(in.owner.data(), offset));
    }
    const auto offset = in.alignment & 0x0c;
    std::memcpy(expected.data() + offset, owner, sizeof(Owner));
    return valid && expected == storage;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && argc != 3) return 2;
    control_image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control_image || !ngi) return 3;
    const auto fast = get<const BYTE*>(control_image, 0x3b0a8);
    struct Slot { unsigned offset, rva; };
    constexpr Slot slots[] = {{0x10, 0x1c540}, {0x1c, 0x240a0}, {0x3c, 0x17d70},
                              {0x44, 0x15d80}, {0x8c, 0x1ca00}};
    if (!fast) return 3;
    for (const auto slot : slots)
        if (get<const BYTE*>(fast, slot.offset) != ngi + slot.rva) return 3;
    mesh_table[0x64 / 4] = reinterpret_cast<Word>(&mesh_sample);
    mesh_table[0x68 / 4] = reinterpret_cast<Word>(&mesh_rotation);
    pivot_table[0x80 / 4] = reinterpret_cast<Word>(&query_pivot);
    scene_table[0x1c / 4] = reinterpret_cast<Word>(&submit_scene);
    scalar_table[0x10 / 4] = reinterpret_cast<Word>(&scalar_call);
    mesh.table = mesh_table.data();
    pivot_provider.table = pivot_table.data();
    scene.table = scene_table.data();
    scalar_provider.table = scalar_table.data();
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1)
        return 4;
    if (argc == 3 && std::wcscmp(argv[2], L"--leaves") == 0) {
        LeafRequest in;
        for (;;) {
            const auto count = std::fread(&in, 1, sizeof(in), stdin);
            if (!count && std::feof(stdin)) break;
            if (count != sizeof(in) || (in.leaf != 0x62e0 && in.leaf != 0x1af0)) return 5;
            LeafResponse out{};
            out.mxcsr = in.mxcsr;
            invoke_leaf(control_image + in.leaf, in.leaf, &in.vector, &out.vector, in.fp.data(),
                        out.fp.data(), &out.mxcsr);
            normalize_fp(out.fp);
            if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 6;
        }
    } else if (argc == 2) {
        Request in;
        for (;;) {
            const auto count = std::fread(&in, 1, sizeof(in), stdin);
            if (!count && std::feof(stdin)) break;
            if (count != sizeof(in)) return 7;
            Response out{};
            if (!run(in, out)) return 8;
            if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 9;
        }
    } else return 10;
    return std::fflush(stdout) == 0 ? 0 : 11;
}
