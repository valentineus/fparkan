// AniMesh.dll RVA 0x93c0 and 0x5500. Build for x86 with MSVC from the repository root.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT tools\oracle\animesh_visibility.cpp
// animesh_visibility.exe <GOG AniMesh.dll> --stdio|--flags
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
using Rebuild = void (__fastcall*)(Word*);
using Release = void (__cdecl*)(void*);

constexpr unsigned max_nodes = 33, max_steps = 8, stride = 0x130;
struct Request { Word nodes, steps; BYTE hidden[max_steps][max_nodes]; };
struct Step { Word length, capacity, ordinals[max_nodes]; };
struct Response { Step steps[max_steps]; };
static_assert(sizeof(Request) == 272 && sizeof(Step) == 140 && sizeof(Response) == 1120);

static bool run_case(BYTE* base, const Request& request, Response& response) {
    if (request.nodes > max_nodes || !request.steps || request.steps > max_steps) return false;
    const auto rebuild = reinterpret_cast<Rebuild>(base + 0x93c0);
    const auto release = reinterpret_cast<Release>(base + 0x1935d);
    std::array<Word, 0x1c4 / 4> model{};
    alignas(4) std::array<BYTE, max_nodes * stride> nodes;
    nodes.fill(0xa5);
    const Word node_base = reinterpret_cast<Word>(nodes.data());
    model[0x1a8 / 4] = request.nodes ? node_base : 0;
    model[0x1ac / 4] = request.nodes;
    bool exact = true;
    for (Word step = 0; step < request.steps && exact; ++step) {
        for (Word i = 0; i < request.nodes; ++i)
            nodes[i * stride + 0x111] = request.hidden[step][i];
        const auto original_nodes = nodes;
        const auto original_model = model;
        const Word old_ptr = model[0x1b8 / 4], old_capacity = model[0x1c0 / 4];
        std::array<Word, max_nodes + 1> old_cells{};
        if (old_capacity > old_cells.size() || (old_capacity && !old_ptr)) {
            exact = false;
            break;
        }
        const auto* old = reinterpret_cast<const Word*>(old_ptr);
        for (Word i = 0; i < old_capacity; ++i) old_cells[i] = old[i];
        rebuild(model.data());
        const Word ptr = model[0x1b8 / 4], length = model[0x1bc / 4], cap = model[0x1c0 / 4];
        if (!ptr || cap > max_nodes + 1 || length > request.nodes || length >= cap ||
            cap < old_capacity || (cap == old_capacity && ptr != old_ptr) || nodes != original_nodes) {
            exact = false;
            break;
        }
        for (unsigned i = 0; i < model.size(); ++i) {
            if (i >= 0x1b8 / 4 && i <= 0x1c0 / 4) continue;
            if (model[i] != original_model[i]) exact = false;
        }
        auto* cells = reinterpret_cast<Word*>(ptr);
        Step& result = response.steps[step];
        result.length = length;
        result.capacity = cap;
        for (Word i = 0; i < length; ++i) {
            const Word address = cells[i];
            if (address < node_base || (address - node_base) % stride ||
                (address - node_base) / stride >= request.nodes) {
                exact = false;
                break;
            }
            result.ordinals[i] = (address - node_base) / stride;
        }
        // Initialize the inactive cells so their preservation can be observed safely.
        for (Word i = length; i < cap; ++i) {
            if (cap == old_capacity && cells[i] != old_cells[i]) exact = false;
            cells[i] = 0xd00d0000 + i;
        }
    }
    if (model[0x1b8 / 4]) release(reinterpret_cast<void*>(model[0x1b8 / 4]));
    return exact;
}

// The flags protocol uses a bounded, acyclic native node graph.
constexpr unsigned flag_nodes = max_nodes, flag_steps = 8;
struct FlagNode { Word parent, flags, derived; };
struct FlagOperation { Word ordinal, mode, mask; };
struct FlagRequest {
    Word nodes, steps, pose[7];
    FlagNode node[flag_nodes];
    FlagOperation operation[flag_steps];
};
struct FlagStep {
    Word result, dirty, length, capacity, before_flags;
    Word flags[flag_nodes], derived[flag_nodes], ordinals[flag_nodes];
};
struct FlagResponse { FlagStep step[flag_steps]; };
static_assert(sizeof(FlagRequest) == (9 + 3 * flag_nodes + 3 * flag_steps) * sizeof(Word));
static_assert(sizeof(FlagStep) == (5 + 3 * flag_nodes) * sizeof(Word));
static_assert(sizeof(FlagResponse) == flag_steps * sizeof(FlagStep));
using ChangeFlags = Word (__stdcall*)(Word*, Word, Word, Word);

static bool run_flags(BYTE* base, const FlagRequest& request, FlagResponse& response) {
    if (!request.nodes || request.nodes > flag_nodes || !request.steps || request.steps > flag_steps ||
        request.pose[6] > 0xff) return false;
    for (Word i = 0; i < request.nodes; ++i) {
        Word parent = i;
        for (Word depth = 0; parent != 0xffffffff; ++depth) {
            if (parent >= request.nodes || depth >= request.nodes) return false;
            parent = request.node[parent].parent;
        }
    }
    for (Word i = 0; i < request.steps; ++i)
        if (request.operation[i].ordinal >= request.nodes) return false;

    const auto rebuild = reinterpret_cast<Rebuild>(base + 0x93c0);
    const auto release = reinterpret_cast<Release>(base + 0x1935d);
    const auto change = reinterpret_cast<ChangeFlags>(base + 0x5500);
    using GetFlags = Word (__stdcall*)(Word*, Word);
    const auto get_flags = reinterpret_cast<GetFlags>(base + 0x54e0);
    std::array<Word, 0x200 / 4> model{};
    std::array<Word, flag_nodes * (stride / 4)> nodes;
    nodes.fill(0xa5a5a5a5);
    std::array<Word, 9> vtable{};
    vtable[0x20 / 4] = reinterpret_cast<Word>(change);
    model[0] = reinterpret_cast<Word>(vtable.data());
    model[0x1a8 / 4] = reinterpret_cast<Word>(nodes.data());
    model[0x1ac / 4] = request.nodes;
    for (Word i = 0; i < 7; ++i) model[(0x1e4 / 4) + i] = request.pose[i];
    for (Word i = 0; i < request.nodes; ++i) {
        Word* const node = nodes.data() + i * (stride / 4);
        node[0x14 / 4] = request.node[i].flags;
        node[0x18 / 4] = request.node[i].parent;
        node[0x110 / 4] = request.node[i].derived;
    }
    rebuild(model.data());
    bool exact = true;
    for (Word s = 0; s < request.steps && exact; ++s) {
        const auto old_nodes = nodes;
        const auto old_model = model;
        const auto& op = request.operation[s];
        FlagStep& out = response.step[s];
        out.before_flags = get_flags(model.data(), op.ordinal);
        if (nodes != old_nodes || model != old_model) { exact = false; break; }
        out.result = change(model.data(), op.ordinal, op.mode, op.mask);
        const auto post_nodes = nodes;
        const auto post_model = model;
        out.dirty = model[0x1fc / 4] & 0xff;
        out.length = model[0x1bc / 4];
        out.capacity = model[0x1c0 / 4];
        const Word ptr = model[0x1b8 / 4];
        if (!ptr || out.length > request.nodes || out.capacity > flag_nodes + 1 ||
            out.length >= out.capacity) { exact = false; break; }
        for (unsigned i = 0; i < model.size(); ++i) {
            if (i >= 0x1b8 / 4 && i <= 0x1c0 / 4) continue;
            const Word mask = i == 0x1fc / 4 ? 0xffffff00u : 0xffffffffu;
            if ((model[i] & mask) != (old_model[i] & mask)) exact = false;
        }
        for (Word n = 0; n < flag_nodes; ++n) {
            const Word start = n * (stride / 4);
            for (Word j = 0; j < stride / 4; ++j) {
                if (n < request.nodes && (j == 0x14 / 4 || j == 0x110 / 4)) continue;
                if (nodes[start + j] != old_nodes[start + j]) exact = false;
            }
            if (n < request.nodes) {
                out.flags[n] = get_flags(model.data(), n);
                out.derived[n] = nodes[start + 0x110 / 4];
            }
        }
        if (nodes != post_nodes || model != post_model) exact = false;
        const auto* cells = reinterpret_cast<const Word*>(ptr);
        const Word first = reinterpret_cast<Word>(nodes.data());
        for (Word i = 0; i < out.length; ++i) {
            const Word address = cells[i];
            if (address < first || (address - first) % stride ||
                (address - first) / stride >= request.nodes) { exact = false; break; }
            out.ordinals[i] = (address - first) / stride;
        }
    }
    if (model[0x1b8 / 4]) release(reinterpret_cast<void*>(model[0x1b8 / 4]));
    return exact;
}

static int flags_stdio(BYTE* base) {
    for (;;) {
        FlagRequest request;
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n) return std::ferror(stdin) ? 4 : (std::fflush(stdout) ? 8 : 0);
        if (n != sizeof(request)) return 5;
        FlagResponse response{};
        if (!run_flags(base, request, response)) return 6;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) return 7;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const bool flags = !std::wcscmp(argv[2], L"--flags");
    if (!flags && std::wcscmp(argv[2], L"--stdio")) return 1;
    const HMODULE image = load_gog_animesh_image(argv[1]);
    if (!image) return 2;
    auto* base = reinterpret_cast<BYTE*>(image);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) {
        FreeLibrary(image);
        return 3;
    }
    if (flags) {
        const int code = flags_stdio(base);
        FreeLibrary(image);
        return code;
    }
    int code = 0;
    for (;;) {
        Request request;
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n) { if (std::ferror(stdin)) code = 4; break; }
        if (n != sizeof(request)) { code = 5; break; }
        Response response{};
        if (!run_case(base, request, response)) { code = 6; break; }
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response)) {
            code = 7;
            break;
        }
    }
    if (std::fflush(stdout)) code = 8;
    FreeLibrary(image);
    return code;
}
