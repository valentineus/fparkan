// Terrain.dll +0x33170. Observe the live ECX/EDX and three stack arguments.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>

using W = std::uint32_t;
static_assert(sizeof(void*) == 4);
constexpr W Method = 0x12345678;
constexpr W Modes[] = {0, 1, 2, 0x80000000, 0xffffffff, 0x12345678};

struct Fixture {
    std::array<W, 8> provider{};
    std::array<W, 1> mesh{};
    std::array<W, 8> table{};
    std::array<W, 4> data{};
    W mode{}, seed{}, calls{};
    W* origin{};
    W* filter{};
    W* hit{};
};
static Fixture* active;

static W __cdecl callback_impl(W* mesh, W mode, W* origin, W* filter, W* hit) {
    auto& f = *active;
    if (mesh != f.mesh.data() || mode != f.mode || origin != f.origin ||
        filter != f.filter || hit != f.hit) std::abort();
    ++f.calls;
    if (hit) *hit = 0x51a00000 ^ mode ^ f.seed;
    return 0xf0000000 ^ mode ^ f.seed;
}

// The engine's virtual method receives ECX, EDX and three stdcall arguments.
__declspec(naked) static W __stdcall callback(W*, W*, W*) {
    __asm {
        push dword ptr [esp+0Ch]
        push dword ptr [esp+0Ch]
        push dword ptr [esp+0Ch]
        push edx
        push ecx
        call callback_impl
        add esp, 14h
        ret 0Ch
    }
}

static W forward(void* entry, W* provider, W mode, W* origin, W* filter, W* hit) {
    W result;
    __asm {
        mov ecx, provider
        mov edx, mode
        push hit
        push filter
        push origin
        call entry
        mov result, eax
    }
    return result;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 || !load_gog_animesh_image(argv[1])) return 2;
    const HMODULE terrain = GetModuleHandleW(L"Terrain.dll");
    if (!terrain) return 3;
    auto* entry = reinterpret_cast<BYTE*>(terrain) + 0x33170;
    for (W mode : Modes) for (W alias = 0; alias < 7; ++alias) {
        Fixture f{};
        f.mode = mode;
        f.seed = 0x7182a3b4 ^ alias;
        f.provider[7] = reinterpret_cast<W>(f.mesh.data());
        f.mesh[0] = reinterpret_cast<W>(f.table.data());
        f.table[7] = reinterpret_cast<W>(&callback);
        for (W i = 0; i < f.data.size(); ++i) f.data[i] = 0x76543210 + i;
        switch (alias) {
        case 0: f.origin = f.data.data(); f.filter = f.data.data() + 1; f.hit = f.data.data() + 2; break;
        case 1: f.origin = f.filter = f.hit = f.data.data(); break;
        case 2: f.filter = f.data.data(); break;
        case 3: f.origin = f.filter = f.data.data(); f.hit = &f.provider[7]; break;
        case 4: f.origin = f.filter = f.data.data(); f.hit = f.mesh.data(); break;
        case 5: f.origin = f.filter = f.data.data(); f.hit = &f.table[7]; break;
        case 6: f.origin = &f.provider[7]; f.filter = f.table.data(); f.hit = &f.data[3]; break;
        }
        active = &f;
        const W eax = forward(entry, f.provider.data(), mode, f.origin, f.filter, f.hit);
        active = nullptr;
        const W p = f.provider[7] == reinterpret_cast<W>(f.mesh.data()) ? 1 : f.provider[7];
        const W m = f.mesh[0] == reinterpret_cast<W>(f.table.data()) ? 2 : f.mesh[0];
        const W t = f.table[7] == reinterpret_cast<W>(&callback) ? Method : f.table[7];
        std::printf("%08x %08x %08x %08x %08x %08x %08x %08x", mode, alias, f.seed, eax, f.calls, p, m, t);
        for (W word : f.data) std::printf(" %08x", word);
        std::puts("");
    }
    return std::fflush(stdout) ? 4 : 0;
}
