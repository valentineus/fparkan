// MisLoad.dll research scene and TRF ownership. Standalone x86 fixture.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
struct Scene {
    std::array<Word, 2> before;
    std::array<Word, 0x138 / 4> words;
    std::array<Word, 2> after;
};
struct Trf {
    std::array<Word, 2> before;
    std::array<Word, 0x80 / 4> words;
    std::array<Word, 2> after;
};
struct State { Scene scene; Trf trf; };
struct Output { Word before, value, after; };
struct Request {
    Word index, id, unknown;
    State initial;
    std::array<Output, 4> outputs;
};
struct Reply {
    std::array<Word, 11> eax;
    std::array<State, 4> states;
    std::array<Output, 4> outputs;
};
static_assert(sizeof(void*) == 4 && sizeof(Request) == 532 && sizeof(Reply) == 1980);
static constexpr Word SceneAddress = 0x20000, TrfAddress = 0x30000;
static constexpr Word SceneTable = 0x1000e130, TrfTable = 0x1000e18c;

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word slot(BYTE* image, Word table, Word offset, Word rva) {
    const Word entry = *reinterpret_cast<const Word*>(table + offset);
    check(entry == ptr(image + rva));
    return entry;
}
static State snapshot(BYTE* image, const Scene& scene, const Trf& trf, bool published) {
    State state = {scene, trf};
    check(state.scene.words[0] == ptr(image + 0xe130));
    check(state.trf.words[0] == ptr(image + 0xe18c));
    check(state.trf.words[1] == ptr(scene.words.data()));
    state.scene.words[0] = SceneTable;
    state.trf.words[0] = TrfTable;
    state.trf.words[1] = SceneAddress;
    if (published) {
        check(state.scene.words[0x130 / 4] == ptr(trf.words.data()));
        state.scene.words[0x130 / 4] = TrfAddress;
    }
    return state;
}

static bool run(BYTE* image, const Request& request, Reply& reply) {
    if (request.index > 1 || (request.id != 0x1b000001 && request.id != 0x1b000002) ||
        request.unknown == 0 || request.unknown == 6 || request.unknown == 0x502)
        return false;
    Scene scene = request.initial.scene;
    Trf trf = request.initial.trf;
    check(scene.words[0] == SceneTable);
    scene.words[0] = ptr(image + 0xe130);
    reply.outputs = request.outputs;
    using Construct = Word(__thiscall*)(Word*, Word*);
    using Query = Word(__fastcall*)(Word*, Word, Word*);
    using GetId = Word(__fastcall*)(Word*);
    using SetId = Word(__stdcall*)(Word*, Word);
    using GetIndex = Word(__stdcall*)(Word*);
    using SetIndex = Word(__stdcall*)(Word*, Word);
    const Word constructed = reinterpret_cast<Construct>(image + 0x28d0)(
        trf.words.data(), scene.words.data());
    check(constructed == ptr(trf.words.data()));
    reply.eax[0] = TrfAddress;
    reply.states[0] = snapshot(image, scene, trf, false);

    // The LoadResearch caller publishes the newly constructed TRF here.
    scene.words[0x130 / 4] = ptr(trf.words.data());
    const Word trf_table = trf.words[0], scene_table = scene.words[0];
    check(trf_table == ptr(image + 0xe18c) && scene_table == ptr(image + 0xe130));
    const auto get_index = reinterpret_cast<GetIndex>(slot(image, trf_table, 0x60, 0x1430));
    const auto set_index = reinterpret_cast<SetIndex>(slot(image, trf_table, 0x5c, 0x2a30));
    const auto get_id = reinterpret_cast<GetId>(slot(image, scene_table, 0x24, 0x27e0));
    const auto set_id = reinterpret_cast<SetId>(slot(image, scene_table, 0x28, 0x27f0));
    const auto query = reinterpret_cast<Query>(slot(image, scene_table, 0, 0x27a0));
    reply.eax[1] = get_index(trf.words.data());
    check(set_index(trf.words.data(), request.index) == ptr(trf.words.data()));
    reply.eax[2] = TrfAddress;
    reply.eax[3] = get_index(trf.words.data());
    reply.states[1] = snapshot(image, scene, trf, true);
    reply.eax[4] = get_id(scene.words.data());
    check(set_id(scene.words.data(), request.id) == ptr(scene.words.data()));
    reply.eax[5] = SceneAddress;
    reply.eax[6] = get_id(scene.words.data());
    reply.states[2] = snapshot(image, scene, trf, true);
    const std::array<Word, 4> ids = {0, 6, 0x502, request.unknown};
    for (unsigned i = 0; i < ids.size(); ++i) {
        auto& output = reply.outputs[i];
        reply.eax[7 + i] = query(scene.words.data(), ids[i], &output.value);
        if (ids[i] == 0 || ids[i] == 6) {
            check(output.value == ptr(scene.words.data()));
            output.value = SceneAddress;
        } else if (ids[i] == 0x502) {
            check(output.value == ptr(trf.words.data()));
            output.value = TrfAddress;
        } else {
            check(output.value == request.outputs[i].value);
        }
    }
    reply.states[3] = snapshot(image, scene, trf, true);
    return true;
}

namespace scene_test {
struct Scene {
    std::array<Word, 2> before;
    std::array<Word, 0x138 / 4> words;
    std::array<Word, 2> after;
};
struct Owner {
    std::array<Word, 2> before;
    std::array<Word, 0x40 / 4> words;
    std::array<Word, 2> after;
};
struct Request {
    Word has_owner, word2, control, status, tags;
    BYTE st[80];
    Scene scene;
    Owner owner;
};
struct Reply {
    Word eax, calls, site, size, os_size, control, status, tags;
    BYTE st[80];
    Scene at_new, scene;
    Owner owner;
    std::array<Word, 0x30 / 4> allocation;
};
static_assert(sizeof(Request) == 508 && sizeof(Reply) == 896);
static constexpr Word SceneAddress = 0x20000, OwnerAddress = 0x50000, AllocationAddress = 0x40000;
static BYTE* image;
static HANDLE heap;
static Scene* current_scene;
static Scene at_new;
static void* allocation;
static Word calls, site, size, os_size;

static __declspec(noinline) void* WINAPI alloc(HANDLE handle, DWORD flags, SIZE_T bytes) {
    const auto* stack = static_cast<const Word*>(_AddressOfReturnAddress());
    FLOATING_SAVE_AREA saved{};
    __asm { fnsave saved }
    check(!allocation && calls == 0 && current_scene != nullptr);
    check(stack[0] == ptr(image + 0x8147) && stack[5] == ptr(image + 0x80f7) &&
          stack[7] == ptr(image + 0x7000) && stack[10] == ptr(image + 0x4bf1));
    check(stack[6] == 0x28 && stack[8] == 0x28 && stack[9] == 1 && stack[11] == 0x28);
    check(handle == heap && flags == 0 && bytes == 0x30);
    check(current_scene->words[0] == ptr(image + 0xe364));
    ++calls;
    site = stack[10] - ptr(image) - 5;
    size = stack[11];
    os_size = bytes;
    at_new = *current_scene;
    at_new.words[0] = 0x1000e364;
    allocation = HeapAlloc(handle, flags, bytes);
    check(allocation != nullptr);
    std::memset(allocation, 0xa5, bytes);
    __asm { frstor saved }
    return allocation;
}

static void setup(BYTE* mapped) {
    image = mapped;
    auto* heap_cell = reinterpret_cast<Word*>(image + 0x12ba4);
    auto* threshold = reinterpret_cast<Word*>(image + 0x105a0);
    check(*heap_cell == 0 && *threshold == 0x3f8);
    // Use the CRT's direct HeapAlloc path with this private heap.
    *threshold = 0;
    heap = HeapCreate(0, 0, 0);
    check(heap != nullptr);
    *heap_cell = ptr(heap);
    DWORD old{}, unused{};
    check(VirtualProtect(image + 0xe034, sizeof(Word), PAGE_READWRITE, &old) != 0);
    *reinterpret_cast<Word*>(image + 0xe034) = reinterpret_cast<Word>(alloc);
    check(VirtualProtect(image + 0xe034, sizeof(Word), old, &unused) != 0);
}

static bool run(const Request& request, Reply& reply) {
    if (request.has_owner > 1 || request.control != 0x007f ||
        request.status > 0x7f7f || request.tags > 0xffff) return false;
    Scene scene = request.scene;
    Owner owner = request.owner;
    current_scene = &scene;
    allocation = nullptr;
    calls = site = size = os_size = 0;
    FLOATING_SAVE_AREA fp{}, host{};
    fp.ControlWord = request.control;
    fp.StatusWord = request.status;
    fp.TagWord = request.tags;
    std::memcpy(fp.RegisterArea, request.st, sizeof(request.st));
    const Word scene_ptr = ptr(scene.words.data());
    const Word owner_ptr = request.has_owner ? ptr(owner.words.data()) : 0;
    const Word word2 = request.word2;
    const Word entry = ptr(image + 0x4be0);
    Word result;
    __asm {
        fnsave host
        frstor fp
        push word2
        push owner_ptr
        mov ecx, scene_ptr
        call entry
        mov result, eax
        fnsave fp
        frstor host
    }
    check(result == scene_ptr && calls == 1 && allocation != nullptr);
    check(scene.words[0] == ptr(image + 0xe308));
    check(scene.words[1] == owner_ptr && scene.words[0x10 / 4] == ptr(allocation));
    scene.words[0] = 0x1000e308;
    scene.words[1] = request.has_owner ? OwnerAddress : 0;
    scene.words[0x10 / 4] = AllocationAddress;
    reply = {};
    reply.eax = SceneAddress;
    reply.calls = calls;
    reply.site = site;
    reply.size = size;
    reply.os_size = os_size;
    reply.control = fp.ControlWord & 0xffff;
    reply.status = fp.StatusWord & 0xffff;
    reply.tags = fp.TagWord & 0xffff;
    std::memcpy(reply.st, fp.RegisterArea, sizeof(reply.st));
    reply.at_new = at_new;
    reply.scene = scene;
    reply.owner = owner;
    std::memcpy(reply.allocation.data(), allocation, sizeof(reply.allocation));
    check(HeapFree(heap, 0, allocation) != 0);
    allocation = nullptr;
    current_scene = nullptr;
    return true;
}

static int serve(BYTE* mapped) {
    setup(mapped);
    int result = 0;
    while (true) {
        Request request;
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        Reply reply;
        if (n != sizeof(request) || !run(request, reply)) { result = 4; break; }
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) { result = 5; break; }
    }
    if (std::fflush(stdout)) result = 6;
    check(HeapDestroy(heap) != 0);
    return result;
}
} // namespace scene_test

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || (std::wcscmp(argv[2], L"--stdio") && std::wcscmp(argv[2], L"--scene-stdio")))
        return 1;
    const std::array<BYTE, 32> sha = {
        0xc6, 0x07, 0x76, 0x2b, 0xb6, 0x7d, 0xb1, 0x4c, 0xa5, 0x30, 0x92, 0x7c, 0x8e, 0x13, 0x47, 0x33,
        0x9b, 0x62, 0xb0, 0xa1, 0x63, 0xac, 0x90, 0xc7, 0x08, 0xee, 0x83, 0x14, 0x22, 0x92, 0xe2, 0xbf};
    auto* image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 77824, sha));
    if (!image) return 2;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 3;
    if (!std::wcscmp(argv[2], L"--scene-stdio")) {
        const int result = scene_test::serve(image);
        FreeLibrary(reinterpret_cast<HMODULE>(image));
        return result;
    }
    while (true) {
        Request request;
        const size_t n = std::fread(&request, 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(request)) return 4;
        Reply reply;
        if (!run(image, request, reply)) return 5;
        if (std::fwrite(&reply, 1, sizeof(reply), stdout) != sizeof(reply)) return 6;
    }
    if (std::fflush(stdout)) return 7;
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
