// Build x86 with MSVC /std:c++17 /Od /EHsc /W4 /WX /MT /arch:IA32.
// Pass the checked Control.dll and a file containing 16 hex words of an
// AniMesh mode-2 matrix. The host callbacks supply controlled test values.
// --tick-vectors accepts binary request packets and returns binary snapshots.
#include "gog_camera.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <fcntl.h>
#include <fstream>
#include <io.h>

using Word = std::uint32_t;
using Matrix = std::array<Word, 16>;
static Matrix raw_node_pose;
static Matrix mock_scene_pose;
static Matrix published_pose;
static unsigned calls;
static bool ticking;
static constexpr Word node = 5;
static std::array<Word, 8> support_request;
static std::array<Word, 5> support_reply_before;

static const Word* __fastcall scene_pose(Word*, Word) {
    if (calls++ != (ticking ? 3u : 0u)) std::abort();
    return mock_scene_pose.data();
}

static Word __fastcall query_bounds(Word*, const Word* matrix_and_id, Word mode, Word* out,
                                    const Word*) {
    if (calls++ != 1 || mode != 2 || matrix_and_id[1] != node ||
        matrix_and_id[0] != reinterpret_cast<Word>(mock_scene_pose.data())) std::abort();
    constexpr Word low[] = {0x3f800000, 0x40000000, 0x40400000};
    constexpr Word high[] = {0x40400000, 0x40800000, 0x40a00000};
    for (unsigned corner = 0; corner < 8; ++corner) {
        for (unsigned axis = 0; axis < 3; ++axis) {
            out[3 * corner + axis] = (corner & (1u << axis)) ? high[axis] : low[axis];
        }
    }
    return 1;
}

static Word __stdcall get_node_pose(Word*, Word ordinal, Word mode, const Word** out) {
    if (calls++ != 2 || ordinal != node || mode != 2) std::abort();
    *out = raw_node_pose.data();
    return 6;
}

static Word __stdcall change_node_flags(Word*, Word ordinal, Word mode, Word mask) {
    if (calls++ != 3 || ordinal != node || mode != 0x100 || mask != 4) std::abort();
    return 1;
}

static Word __stdcall extent(Word*, Word mode, Word* out) {
    if (calls++ != 0 || mode != 2 || out[0] || out[1] || out[2] || out[3]) std::abort();
    out[3] = 0x3f800000;
    return 1;
}

static Word __stdcall gravity(Word*, const Word** out) {
    static constexpr Word scalar = 0x41200000;
    if (calls++ != 1) std::abort();
    *out = &scalar;
    return 1;
}

static Word __stdcall publish(Word*, Word ordinal, Word mode, const Word* matrix) {
    if (calls++ != 2 || ordinal != node || mode != 2) std::abort();
    std::copy_n(matrix, published_pose.size(), published_pose.begin());
    return 1;
}

static Word __fastcall collider(Word*, const Word* matrix_and_id, Word mode, Word* out,
                                const Word*) {
    if (calls++ != 4 || mode != 2 || matrix_and_id[1] != node ||
        matrix_and_id[0] != reinterpret_cast<Word>(mock_scene_pose.data())) std::abort();
    out[2] = 0x40400000;
    out[3] = 0x3f800000;
    return 1;
}

static Word __fastcall terrain(Word*, Word selector, const Word* point, const Word* request,
                               Word* reply) {
    if (calls++ != 5 || selector != 2 || point[2] != 0x40400000) std::abort();
    std::copy_n(request, support_request.size(), support_request.begin());
    std::copy_n(reply, support_reply_before.size(), support_reply_before.begin());
    reply[7] = 0x3f800000;
    return 1;
}

struct Input { Word kind, force, provider_mass, owner_class; bool appends; };
struct FloatState {
    Word control = 0x007f, status = 0, tags = 0xffff, pointers[4]{};
    BYTE st[80]{};
    Word mxcsr = 0x1f80;
};
static_assert(offsetof(FloatState, mxcsr) == 108);

static void print_state(const FloatState& fp, Word scratch) {
    std::printf("fp cw=%04x sw=%04x tw=%04x mxcsr=%08x length_cell=%08x st=",
                fp.control & 0xffff, fp.status & 0xffff, fp.tags & 0xffff, fp.mxcsr, scratch);
    for (BYTE value : fp.st) std::printf("%02x", value);
    std::printf("\n");
}

static void print_row(const Word* row, Word count, Word capacity, Word flags) {
    std::printf("row count=%u capacity=%u flags=%08x bytes=", count, capacity, flags);
    const auto bytes = reinterpret_cast<const BYTE*>(row);
    for (unsigned i = 0; i < 0x88; ++i) {
        if (i >= 0x69 && i <= 0x6b) std::printf("--");
        else std::printf("%02x", bytes[i]);
    }
    std::printf("\n");
}

static void native_invoke(const BYTE* function, Word* owner, const Word* damage, FloatState* fp) {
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

static Word native_tick(const BYTE* function, Word* owner, Word now, FloatState* fp, Word bias) {
    alignas(16) BYTE saved[512];
    Word entry_alignment;
    __asm {
        fxsave saved
        mov eax, fp
        frstor [eax]
        ldmxcsr [eax+108]
        sub esp, bias
        push now
        mov ecx, owner
        lea eax, [esp-4]
        and eax, 15
        mov entry_alignment, eax
        call function
        add esp, bias
        mov eax, fp
        stmxcsr [eax+108]
        fnsave [eax]
        fxrstor saved
    }
    return entry_alignment;
}

using MotionRow = std::array<Word, 0x88 / 4>;
struct TickFeedback { Word query, hit, write_mask, after_collider, after_query; };
struct TickInput {
    Word count, marker, now, gravity, deadline, extension, mxcsr, length_cell;
    std::array<TickFeedback, 2> feedback;
    std::array<MotionRow, 3> rows;
};
struct TickOutput {
    Word marker, count, capacity, deadline;
    std::array<Word, 3> flags;
    Word control, status, tags, mxcsr, length_cell, event_count;
    std::array<Word, 10> events;
    std::array<Matrix, 2> matrices;
    std::array<MotionRow, 3> rows;
    std::array<BYTE, 80> registers;
};
static_assert(sizeof(TickInput) == 480 && sizeof(TickOutput) == 708);

struct TickContext {
    const TickInput& input;
    TickOutput& output;
    Matrix scene{};
    Word ordinal = 0;
    bool reply_written = false;
    std::array<Word, 4> last_reply{};

    void event(Word code) {
        if (output.event_count == output.events.size()) std::abort();
        output.events[output.event_count++] = code;
    }

    void update_deadline(Word write_bit, Word value) {
        if (input.feedback[ordinal - 1].write_mask & write_bit)
            output.rows[ordinal - 1][0x6c / 4] = value;
    }
};
static TickContext* tick_context;

static Word __stdcall tick_extent(Word*, Word mode, Word* out) {
    if (mode != 2 || out[0] || out[1] || out[2] || out[3]) std::abort();
    tick_context->event(1);
    out[3] = 0x3f800000;
    return 1;
}

static Word __stdcall tick_gravity(Word*, const Word** out) {
    tick_context->event(2);
    *out = &tick_context->input.gravity;
    return 1;
}

static Word __stdcall tick_publish(Word*, Word ordinal, Word mode, const Word* matrix) {
    auto& ctx = *tick_context;
    if (!ordinal || ordinal > ctx.input.count || mode != 2) std::abort();
    ctx.ordinal = ordinal;
    ctx.event(0x100 | ordinal);
    std::copy_n(matrix, 16, ctx.output.matrices[ordinal - 1].begin());
    return 1;
}

static const Word* __fastcall tick_scene(Word*, Word) {
    auto& ctx = *tick_context;
    ctx.event(0x200 | ctx.ordinal);
    return ctx.scene.data();
}

static Word __fastcall tick_collider(Word*, const Word* scene_and_ordinal, Word mode, Word* out,
                                     const Word* options) {
    auto& ctx = *tick_context;
    constexpr Word expected[] = {0xfff, 0, 0, 1};
    if (mode != 2 || scene_and_ordinal[0] != reinterpret_cast<Word>(ctx.scene.data()) ||
        scene_and_ordinal[1] != ctx.ordinal || out[0] || out[1] || out[2] || out[3] ||
        !std::equal(std::begin(expected), std::end(expected), options)) std::abort();
    ctx.event(0x300 | ctx.ordinal);
    ctx.update_deadline(1, ctx.input.feedback[ctx.ordinal - 1].after_collider);
    out[2] = 0x40400000;
    out[3] = 0x3f800000;
    return 1;
}

static Word __fastcall tick_query(Word*, Word selector, const Word* point, const Word* request,
                                  Word* reply) {
    auto& ctx = *tick_context;
    constexpr Word expected_point[] = {0, 0, 0x40400000, 0x3f800000};
    constexpr Word expected_request[] = {0xa, 0, 0, 0, 0, 8, 0, 0};
    constexpr Word expected_key[] = {0, 0xfffffffe, 0xffffffff, 0xffffffff, 0xffffffff};
    if (selector != 2 || !std::equal(std::begin(expected_point), std::end(expected_point), point) ||
        !std::equal(std::begin(expected_request), std::end(expected_request), request) ||
        !std::equal(std::begin(expected_key), std::end(expected_key), reply) ||
        (ctx.reply_written && !std::equal(ctx.last_reply.begin(), ctx.last_reply.end(), reply + 5)))
        std::abort();
    ctx.event(0x400 | ctx.ordinal);
    const auto& feedback = ctx.input.feedback[ctx.ordinal - 1];
    ctx.update_deadline(2, feedback.after_query);
    ctx.reply_written = true;
    ctx.last_reply = {0x10203040, 0x50607080, feedback.hit, 0x90abcdef};
    std::copy(ctx.last_reply.begin(), ctx.last_reply.end(), reply + 5);
    return feedback.query;
}

static bool tick_packet(const BYTE* entry, Word& length_cell, const TickInput& input,
                        TickOutput& output) {
    constexpr unsigned stride = 0x2c / 4;
    if (input.count > 2 || input.mxcsr > 0xffff || (input.mxcsr & 0x1f80) != 0x1f80) return false;
    for (Word i = 0; i < input.count; ++i)
        if (input.rows[i][0x64 / 4] != i + 1 || input.feedback[i].write_mask > 3) return false;

    std::array<Word, 0x5a0 / 4> owner{};
    std::array<Word, 3 * stride> provider_rows{};
    std::array<Word, 10> scene_table{}, extent_table{};
    std::array<Word, 9> world_table{};
    std::array<Word, 6> mesh_table{};
    std::array<Word, 4> collider_table{};
    scene_table[0x24 / 4] = reinterpret_cast<Word>(&tick_scene);
    mesh_table[0x14 / 4] = reinterpret_cast<Word>(&tick_publish);
    extent_table[0x24 / 4] = reinterpret_cast<Word>(&tick_extent);
    collider_table[0x0c / 4] = reinterpret_cast<Word>(&tick_collider);
    world_table[0x10 / 4] = reinterpret_cast<Word>(&tick_gravity);
    world_table[0x20 / 4] = reinterpret_cast<Word>(&tick_query);
    const std::array<Word, 5> receivers{
        reinterpret_cast<Word>(scene_table.data()), reinterpret_cast<Word>(mesh_table.data()),
        reinterpret_cast<Word>(extent_table.data()), reinterpret_cast<Word>(collider_table.data()),
        reinterpret_cast<Word>(world_table.data())};
    owner[0x1c / 4] = reinterpret_cast<Word>(&receivers[0]);
    owner[0x20 / 4] = reinterpret_cast<Word>(&receivers[1]);
    owner[0x24 / 4] = reinterpret_cast<Word>(&receivers[2]);
    owner[0x28 / 4] = reinterpret_cast<Word>(&receivers[3]);
    owner[0x44 / 4] = reinterpret_cast<Word>(&receivers[4]);
    owner[0x4b8 / 4] = input.extension;
    owner[0x55c / 4] = reinterpret_cast<Word>(provider_rows.data());
    owner[0x560 / 4] = 3;
    owner[0x568 / 4] = input.marker;
    owner[0x56c / 4] = reinterpret_cast<Word>(output.rows.data());
    owner[0x570 / 4] = input.count;
    owner[0x574 / 4] = 3;
    owner[0x59c / 4] = input.deadline;
    provider_rows[0x28 / 4] = 0x110;
    for (Word i : {1, 2}) {
        provider_rows[i * stride + 1] = 0xffffffff;
        provider_rows[i * stride + 0x28 / 4] = 0x40;
    }
    auto expected_owner = owner;
    auto expected_provider = provider_rows;
    output.rows = input.rows;
    TickContext context{input, output};
    tick_context = &context;
    FloatState fp{};
    fp.mxcsr = input.mxcsr;
    length_cell = input.length_cell;
    native_tick(entry, owner.data(), input.now, &fp, 0);
    tick_context = nullptr;

    output.marker = owner[0x568 / 4];
    output.count = owner[0x570 / 4];
    output.capacity = owner[0x574 / 4];
    output.deadline = owner[0x59c / 4];
    expected_owner[0x570 / 4] = output.count;
    expected_owner[0x59c / 4] = output.deadline;
    for (Word i = 0; i < output.flags.size(); ++i) {
        output.flags[i] = provider_rows[i * stride + 0x28 / 4];
        expected_provider[i * stride + 0x28 / 4] = output.flags[i];
    }
    output.control = fp.control & 0xffff;
    output.status = fp.status & 0xffff;
    output.tags = fp.tags & 0xffff;
    output.mxcsr = fp.mxcsr;
    output.length_cell = length_cell;
    const unsigned top = (output.status >> 11) & 7;
    for (unsigned i = 0; i < 8; ++i)
        std::copy_n(fp.st + 10 * i, 10, output.registers.begin() + 10 * ((i + top) & 7));
    return owner == expected_owner && provider_rows == expected_provider &&
        output.count <= input.count && output.rows.back() == input.rows.back();
}

static int tick_vectors(const BYTE* entry, Word& length_cell) {
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 4;
    for (;;) {
        TickInput input;
        const auto size = std::fread(&input, 1, sizeof(input), stdin);
        if (!size && std::feof(stdin)) return 0;
        TickOutput output{};
        if (size != sizeof(input) || !tick_packet(entry, length_cell, input, output) ||
            std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

static bool run(const BYTE* image, const Input& input, const Word* scratch, Word bias) {
    const auto function = image + 0x102a0;
    constexpr Word stride = 0x88 / 4, provider_stride = 0x2c / 4;
    std::array<Word, 0x5a0 / 4> owner{};
    std::array<Word, 2 * stride> queue{};
    std::array<Word, 6 * provider_stride> provider_rows{};
    std::array<Word, 10> scene_table{}, mesh_table{}, extent_table{};
    std::array<Word, 9> world_table{};
    std::array<Word, 5> provider_table{};
    scene_table[0x24 / 4] = reinterpret_cast<Word>(&scene_pose);
    mesh_table[0x10 / 4] = reinterpret_cast<Word>(&get_node_pose);
    mesh_table[0x14 / 4] = reinterpret_cast<Word>(&publish);
    mesh_table[0x20 / 4] = reinterpret_cast<Word>(&change_node_flags);
    provider_table[0x0c / 4] = reinterpret_cast<Word>(&collider);
    provider_table[0x10 / 4] = reinterpret_cast<Word>(&query_bounds);
    extent_table[0x24 / 4] = reinterpret_cast<Word>(&extent);
    world_table[0x10 / 4] = reinterpret_cast<Word>(&gravity);
    world_table[0x20 / 4] = reinterpret_cast<Word>(&terrain);
    auto scene = reinterpret_cast<Word>(scene_table.data());
    auto mesh = reinterpret_cast<Word>(mesh_table.data());
    auto provider = reinterpret_cast<Word>(provider_table.data());
    auto scene_extent = reinterpret_cast<Word>(extent_table.data());
    auto world = reinterpret_cast<Word>(world_table.data());
    owner[0x1c / 4] = reinterpret_cast<Word>(&scene);
    owner[0x20 / 4] = reinterpret_cast<Word>(&mesh);
    owner[0x24 / 4] = reinterpret_cast<Word>(&scene_extent);
    owner[0x28 / 4] = reinterpret_cast<Word>(&provider);
    owner[0x44 / 4] = reinterpret_cast<Word>(&world);
    owner[0x50 / 4] = input.owner_class;
    owner[0xe4 / 4] = 0x44750000; // 980 ms
    owner[0x55c / 4] = reinterpret_cast<Word>(provider_rows.data());
    owner[0x560 / 4] = 6;
    owner[0x56c / 4] = reinterpret_cast<Word>(queue.data());
    owner[0x574 / 4] = 2;
    provider_rows[0x28 / 4] = 0x110;
    for (unsigned i = 1; i < 6; ++i) provider_rows[i * provider_stride + 1] = 0xffffffff;
    auto* row = provider_rows.data() + node * provider_stride;
    row[1] = 4;
    row[0x20 / 4] = input.provider_mass;
    std::array<Word, 14> damage{};
    damage[0] = reinterpret_cast<Word>(&input.kind);
    damage[0x28 / 4] = 0x3f800000;
    damage[0x34 / 4] = input.force;
    calls = 0;
    FloatState fp{};
    print_state(fp, *scratch);
    native_invoke(function, owner.data(), damage.data(), &fp);
    std::printf("class=%u kind=%u force=%08x mass=%08x callbacks=%u count=%u flags=%08x "
                "CSR=%08x SW=%04x TW=%04x length_cell=%08x\n",
                input.owner_class, input.kind, input.force, input.provider_mass, calls,
                owner[0x570 / 4], row[0x28 / 4], fp.mxcsr,
                fp.status & 0xffff, fp.tags & 0xffff, *scratch);
    print_state(fp, *scratch);
    if (owner[0x570 / 4] != static_cast<Word>(input.appends) ||
        row[0x28 / 4] != (input.appends ? 0x40u : 0u) ||
        calls != (input.owner_class == 3 ? 0u : input.appends ? 4u : 3u)) return false;
    if (!input.appends) return true;
    std::printf("motion");
    for (unsigned cell : {0, 1, 2, 3, 4, 5, 6, 7, 8, 0x64 / 4,
                          0x6c / 4, 0x70 / 4, 0x74 / 4, 0x78 / 4, 0x7c / 4, 0x80 / 4, 0x84 / 4})
        std::printf(" %08x", queue[cell]);
    std::printf(" rotate=%02x matrix", queue[0x68 / 4] & 0xff);
    for (unsigned i = 0; i < 16; ++i) std::printf(" %08x", queue[0x24 / 4 + i]);
    std::printf("\n");
    print_row(queue.data(), owner[0x570 / 4], owner[0x574 / 4], row[0x28 / 4]);
    calls = 0;
    native_invoke(function, owner.data(), damage.data(), &fp);
    if (calls != 0 || owner[0x570 / 4] != 1) return false;
    ticking = true;
    const Word alignment = native_tick(image + 0x13180, owner.data(), 0x447a0000, &fp, bias);
    std::printf("tick now=%08x entry_alignment=%u callbacks=%u count=%u flags=%08x CSR=%08x "
                "SW=%04x TW=%04x length_cell=%08x matrix", queue[0], alignment, calls,
                owner[0x570 / 4], row[0x28 / 4], fp.mxcsr, fp.status & 0xffff,
                fp.tags & 0xffff, *scratch);
    for (Word word : published_pose) std::printf(" %08x", word);
    std::printf("\n");
    std::printf("terrain selector=2 reply_z=%08x request", 0x3f800000u);
    for (Word word : support_request) std::printf(" %08x", word);
    std::printf(" reply_before");
    for (Word word : support_reply_before) std::printf(" %08x", word);
    std::printf("\n");
    print_state(fp, *scratch);
    print_row(queue.data(), owner[0x570 / 4], owner[0x574 / 4], row[0x28 / 4]);
    if (calls != 6 || queue[0] != 0x447a0000 || owner[0x570 / 4] != 1 ||
        row[0x28 / 4] != 0x40 || published_pose == raw_node_pose) return false;
    calls = 0;
    const Word final_alignment = native_tick(image + 0x13180, owner.data(), 0x4578c000, &fp, bias);
    ticking = false;
    std::printf("tick now=%08x entry_alignment=%u callbacks=%u count=%u flags=%08x\n",
                queue[0], final_alignment, calls, owner[0x570 / 4], row[0x28 / 4]);
    for (Word word : published_pose) std::printf(" %08x", word);
    std::printf("\n");
    print_state(fp, *scratch);
    print_row(queue.data(), owner[0x570 / 4], owner[0x574 / 4], row[0x28 / 4]);
    return calls == 5 && owner[0x570 / 4] == 0 && row[0x28 / 4] == 0x100;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 2;
    const auto image = reinterpret_cast<const BYTE*>(
        load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 3;
    auto& length_cell = *reinterpret_cast<Word*>(ngi + 0x3722c);
    if (std::wcscmp(argv[2], L"--tick-vectors") == 0)
        return tick_vectors(image + 0x13180, length_cell);
    std::ifstream input{std::filesystem::path(argv[2])};
    for (auto& word : raw_node_pose) if (!(input >> std::hex >> word)) return 4;
    const auto enabled = image[0x424a0];
    const auto duration = *reinterpret_cast<const Word*>(image + 0x424a4);
    std::printf("detached_enabled=%u duration=%08x\n", static_cast<unsigned>(enabled), duration);
    if (enabled != 1 || duration != 0x453b8000) return 5;
    constexpr Input vectors[] = {
        {2, 0x40a00000, 0x3f800000, 4, true},
        {1, 0x40a00000, 0x3f800000, 4, true},
        {2, 0x40a00000, 0x3f000000, 4, true},
        {2, 0x40a00000, 0x44098000, 4, true},
        {2, 0x3ecccccd, 0x44098000, 4, true},
        {2, 0, 0x3f800000, 4, false},
        {2, 0x40a00000, 0x3f800000, 3, false},
    };
    for (const auto& vector : vectors) {
        if (!run(image, vector, &length_cell, 0)) return 6;
    }
    for (Word bias : {4, 8, 12}) {
        if (!run(image, vectors[0], &length_cell, bias)) return 7;
    }
    return 0;
}
