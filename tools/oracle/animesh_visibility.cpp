// AniMesh.dll RVA 0x93c0. Build for x86 with MSVC from the repository root.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT tools\oracle\animesh_visibility.cpp
// animesh_visibility.exe <GOG AniMesh.dll> --stdio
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

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    const HMODULE image = load_gog_animesh_image(argv[1]);
    if (!image) return 2;
    auto* base = reinterpret_cast<BYTE*>(image);
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) {
        FreeLibrary(image);
        return 3;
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
