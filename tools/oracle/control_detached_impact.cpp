// Standalone x86 oracle for Control.dll 0x102a0. Binary input and output are
// fixed-size packets. The caller supplies valid, acyclic provider rows.
#include "gog_camera.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Row = std::array<Word, 11>;
using Bounds = std::array<Word, 24>;
using Motion = std::array<Word, 34>;

struct Input {
    Word enabled, owner_class, ordinal, kind, clock, duration, mxcsr, cell;
    Word mutation, mutation_value;
    std::array<Word, 14> damage;
    std::array<Word, 16> matrix;
    std::array<Row, 5> rows;
    std::array<Bounds, 5> bounds;
};

struct Output {
    Word count, capacity, control, status, tags, mxcsr, cell, event_count;
    std::array<Word, 16> events;
    std::array<Row, 5> rows;
    Motion motion;
    std::array<BYTE, 80> registers;
};
static_assert(sizeof(Input) == (10 + 14 + 16 + 55 + 120) * 4);
static_assert(sizeof(Output) == (8 + 16 + 55 + 34) * 4 + 80);

struct Context {
    const Input& input;
    Output& output;
    std::array<Row, 5>& rows;
    std::array<Word, 14>& damage;
    Word kind;
    Word scene = 0;
    void event(Word value) {
        if (output.event_count == output.events.size()) std::abort();
        output.events[output.event_count++] = value;
    }
};
static Context* context;

static Word* __fastcall scene(Word*, Word) {
    context->event(1);
    return &context->scene;
}
static Word __fastcall bounds(Word*, const Word* scene_and_node, Word mode,
                               Word* out, const Word*) {
    if (scene_and_node[0] != reinterpret_cast<Word>(&context->scene) ||
        scene_and_node[1] >= 5 || mode != 2) std::abort();
    const Word node = scene_and_node[1];
    context->event(0x200 | node);
    if ((context->input.mutation & 4) && node == 2)
        context->rows[2][8] = context->input.mutation_value;
    std::copy(context->input.bounds[node].begin(), context->input.bounds[node].end(), out);
    return 1;
}
static Word __stdcall pose(Word*, Word node, Word mode, const Word** out) {
    if (mode != 2) std::abort();
    context->event(0x300 | node);
    if (context->input.mutation & 1) context->kind ^= 3;
    if (context->input.mutation & 2) context->damage[7] = context->input.mutation_value;
    if (context->input.mutation & 8) context->rows[node][10] |= 0x80000000;
    *out = context->input.matrix.data();
    return 6;
}
static Word __stdcall flags(Word*, Word node, Word mode, Word mask) {
    if (mode != 0x100 || mask != 4) std::abort();
    context->event(0x400 | node);
    return 1;
}

struct FloatState {
    Word control = 0x007f, status = 0, tags = 0xffff, pointers[4]{};
    BYTE st[80]{};
    Word mxcsr = 0x1f80;
};
static_assert(offsetof(FloatState, mxcsr) == 108);

static void prepare_stack(FloatState& fp) {
    alignas(16) BYTE saved[512];
    const Word one = 0x3f800000, negative = 0xc0200000;
    auto* state = &fp;
    __asm {
        fxsave saved
        mov eax, state
        frstor [eax]
        fld dword ptr [one]
        fld dword ptr [negative]
        fnsave [eax]
        fxrstor saved
    }
}

static void invoke(const BYTE* function, Word* owner, Word node, const Word* damage,
                   FloatState* fp) {
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        push damage
        push node
        mov ecx, owner
        call function
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
}

static void invoke_subtree(const BYTE* function, Word* owner, Word node, Word* bounds,
                           Word* mass, FloatState* fp) {
    alignas(16) BYTE saved[512];
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        push mass
        push bounds
        push node
        mov ecx, owner
        call function
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
}

static Word invoke_motion_init(const BYTE* function, BYTE* row) {
    Word result = 0;
    __asm {
        mov ecx, row
        call function
        cmp eax, row
        jne failed
        test ecx, ecx
        jne failed
        mov result, 1
    failed:
    }
    return result;
}

static int run_motion_init(const BYTE* function) {
    for (;;) {
        // Four guard bytes on either side of the 0x88-byte record.
        std::array<BYTE, 0x90> bytes{};
        auto size = std::fread(bytes.data(), 1, bytes.size(), stdin);
        if (!size && std::feof(stdin)) return 0;
        if (size != bytes.size()) return 4;
        Word result = invoke_motion_init(function, bytes.data() + 4);
        if (std::fwrite(bytes.data(), 1, bytes.size(), stdout) != bytes.size() ||
            std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 4;
    }
}

static bool run(BYTE* image, Word& cell, const Input& input, Output& output) {
    if (input.ordinal >= 5 || input.enabled > 1 || input.mxcsr > 0xffff ||
        (input.mxcsr & 0x1f80) != 0x1f80) return false;
    for (Word i = 0; i < 5; ++i)
        if (input.rows[i][1] != 0xffffffff && input.rows[i][1] >= i) return false;

    std::array<Word, 0x5a0 / 4> owner{};
    std::array<Row, 5> rows = input.rows;
    std::array<Motion, 2> queue{};
    std::array<Word, 10> scene_table{}, bounds_table{};
    std::array<Word, 9> mesh_table{};
    scene_table[0x24 / 4] = reinterpret_cast<Word>(&scene);
    bounds_table[0x10 / 4] = reinterpret_cast<Word>(&bounds);
    mesh_table[0x10 / 4] = reinterpret_cast<Word>(&pose);
    mesh_table[0x20 / 4] = reinterpret_cast<Word>(&flags);
    std::array<Word, 3> receivers{
        reinterpret_cast<Word>(scene_table.data()),
        reinterpret_cast<Word>(mesh_table.data()),
        reinterpret_cast<Word>(bounds_table.data())};
    owner[0x1c / 4] = reinterpret_cast<Word>(&receivers[0]);
    owner[0x20 / 4] = reinterpret_cast<Word>(&receivers[1]);
    owner[0x28 / 4] = reinterpret_cast<Word>(&receivers[2]);
    owner[0x50 / 4] = input.owner_class;
    owner[0xe4 / 4] = input.clock;
    owner[0x55c / 4] = reinterpret_cast<Word>(rows.data());
    owner[0x560 / 4] = 5;
    owner[0x56c / 4] = reinterpret_cast<Word>(queue.data());
    owner[0x574 / 4] = 2;
    auto damage = input.damage;
    *reinterpret_cast<BYTE*>(image + 0x424a0) = static_cast<BYTE>(input.enabled);
    *reinterpret_cast<Word*>(image + 0x424a4) = input.duration;
    cell = input.cell;
    FloatState fp{};
    if (input.mutation & 0x200) prepare_stack(fp);
    fp.mxcsr = input.mxcsr;
    Context ctx{input, output, rows, damage, input.kind};
    damage[0] = reinterpret_cast<Word>(&ctx.kind);
    context = &ctx;
    if (input.mutation & 0x100) {
        std::array<Word, 24> result{};
        Word mass = 0;
        invoke_subtree(image + 0x10760, owner.data(), input.ordinal, result.data(), &mass, &fp);
        std::copy(result.begin(), result.end(), output.motion.begin());
        output.motion[24] = mass;
    } else {
        invoke(image + 0x102a0, owner.data(), input.ordinal, damage.data(), &fp);
    }
    context = nullptr;
    if (owner[0x570 / 4] > 1 || owner[0x574 / 4] != 2) return false;
    output.count = owner[0x570 / 4];
    output.capacity = owner[0x574 / 4];
    output.control = fp.control & 0xffff;
    output.status = fp.status & 0xffff;
    output.tags = fp.tags & 0xffff;
    output.mxcsr = fp.mxcsr;
    output.cell = cell;
    output.rows = rows;
    if (output.count) {
        output.motion = queue[0];
        // The source stack never initializes these three padding bytes.
        auto bytes = reinterpret_cast<BYTE*>(output.motion.data());
        bytes[0x69] = bytes[0x6a] = bytes[0x6b] = 0;
    }
    const unsigned top = (output.status >> 11) & 7;
    for (unsigned i = 0; i < 8; ++i)
        std::copy_n(fp.st + 10 * i, 10, output.registers.begin() + 10 * ((i + top) & 7));
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if ((argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"--motion-init") != 0)) ||
        _setmode(_fileno(stdin), _O_BINARY) < 0 ||
        _setmode(_fileno(stdout), _O_BINARY) < 0) return 2;
    auto image = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    if (!image) return 3;
    if (argc == 3) return run_motion_init(image + 0x129d0);
    auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!ngi) return 3;
    auto& cell = *reinterpret_cast<Word*>(ngi + 0x3722c);
    for (;;) {
        Input input{};
        auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        Output output{};
        if (size != sizeof(input) || !run(image, cell, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 4;
    }
}
