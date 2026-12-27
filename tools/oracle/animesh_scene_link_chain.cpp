// AniMesh scene attach/detach through the original scene and mesh callbacks.
#include "gog_animesh.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using W = std::uint32_t;
constexpr W Base = 0x24000000, Parent = Base + 0x100, Child = Base + 0x900;
constexpr W Mesh = Base + 0x1100, Table = Base + 0x1500, OtherTable = Base + 0x1680;
constexpr W Other = Base + 0x1700, Provider = Base + 0x1800, List = Base + 0x1900;
constexpr W Scenes = Base + 0x1a00, Providers = Base + 0x1b00, Allocation = Base + 0x1c00;
constexpr W NewTable = Base + 0x1e00, DirtyMarker = 0xface0003;
constexpr W SecondTable = Base + 0x1e80, SecondDirtyMarker = 0xface0004;
constexpr W Delegate = Base + 0x1f00, DelegateTable = Base + 0x1f80;
constexpr W Arena = 4096, Events = 32, EventWords = 6;
using Request = std::array<W, 2>;
using Reply = std::array<W, 4 + Events * EventWords + 2 * Arena>;
static W* memory;
static BYTE* image;
static Request input;
static W events[Events][EventWords], event_count, allocations, q6;
static W& field(W address) { return memory[(address - Base) / 4]; }
static void event(std::array<W, EventWords> e) {
    if (event_count >= Events) std::abort();
    std::memcpy(events[event_count++], e.data(), sizeof(e));
}
static W __fastcall query(W self, W id, W* out) {
    event({1, self, id, id == 0x18 ? 0 : *out, 0, 0});
    if (id == 6) {
        ++q6;
        if ((input[0] & 0x800) && q6 == 4) return 0;
        *out = self == Delegate ? Parent : self;
        return (input[0] & (q6 % 2 ? 16u : 32u)) ? 0 : 1;
    }
    if (id == 0xb || id == 0x18) {
        if (input[0] & (id == 0xb ? 8u : 4u)) return 0;
        *out = Provider;
        return 0x80000001u;
    }
    std::abort();
}
static W __fastcall other_notify(W self, W code, W* packet) {
    event({5, self, code, packet[0], packet[1], 0});
    if ((input[0] & 0x400) && packet[0] == 7) {
        std::memcpy(&field(NewTable), &field(Table), 0x54);
        // The replacement slot is resolved after this callback returns.
        extern W __stdcall dirty(W);
        field(NewTable + 0x30) = reinterpret_cast<W>(&dirty);
        field(Child) = NewTable;
    }
    return 0xdead0000u | packet[0];
}
extern W __stdcall dirty_second(W);
static W __cdecl dirty_record(W scene, W eax) {
    event({6, scene, eax, 0, 0, 0});
    if (field(Child) == NewTable) {
        std::memcpy(&field(SecondTable), &field(NewTable), 0x54);
        field(SecondTable + 0x30) = reinterpret_cast<W>(&dirty_second);
        field(Child) = SecondTable;
    }
    return 0xdeadbeefu;
}
static W __cdecl dirty_second_record(W scene, W eax) {
    event({7, scene, eax, 0, 0, 0});
    return 0xcafebabeu;
}
__declspec(naked) W __stdcall dirty(W) {
    __asm {
        push eax
        push dword ptr [esp + 8]
        call dirty_record
        add esp, 8
        ret 4
    }
}
__declspec(naked) W __stdcall dirty_second(W) {
    __asm {
        push eax
        push dword ptr [esp + 8]
        call dirty_second_record
        add esp, 8
        ret 4
    }
}
static void* __cdecl allocate(W bytes) {
    W address = Allocation + allocations++ * 0x80;
    event({3, bytes, address, 0, 0, 0});
    return reinterpret_cast<void*>(address);
}
static void __cdecl release(void* address) {
    event({4, reinterpret_cast<W>(address), 0, 0, 0, 0});
}
static W __stdcall report(const char* message) {
    W site = reinterpret_cast<W>(message) - reinterpret_cast<W>(image);
    if (site != 0x225f8 && site != 0x22690 && site != 0x22638 && site != 0x22730 && site != 0x226d8)
        std::abort();
    event({2, site, 0, 0, 0, 0});
    return 0x68000000u | site;
}
static void hook(W site, W original, W target) {
    BYTE* at = image + site;
    W displacement;
    std::memcpy(&displacement, at + 1, 4);
    if (*at != 0xe8 || reinterpret_cast<W>(at + 5) + displacement != reinterpret_cast<W>(image + original))
        std::abort();
    DWORD protection, ignored;
    if (!VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection)) std::abort();
    displacement = target - reinterpret_cast<W>(at + 5);
    std::memcpy(at + 1, &displacement, 4);
    if (!FlushInstructionCache(GetCurrentProcess(), at, 5) ||
        !VirtualProtect(at, 5, protection, &ignored)) std::abort();
}
static void invoke(W rva, W joint, W& result) {
    W entry = reinterpret_cast<W>(image + rva), parent = Parent, child = Child, value;
    if (rva == 0x17580) {
        __asm {
            push joint
            push child
            push parent
            mov ecx, child
            call dword ptr [entry]
            mov value, eax
        }
    } else if (rva == 0x1f80) {
        __asm {
            push child
            push parent
            mov ecx, child
            mov eax, parent
            mov eax, dword ptr [eax]
            call dword ptr [eax + 0x14]
            mov value, eax
        }
    } else {
        __asm {
            push child
            push parent
            mov ecx, child
            call dword ptr [entry]
            mov value, eax
        }
    }
    result = value;
}
static void normalize(W address, W expected, W canonical) {
    if (field(address) != expected) std::abort();
    field(address) = canonical;
}
static void snapshot(W* out) {
    std::array<W, Arena> saved;
    std::memcpy(saved.data(), memory, sizeof(saved));
    if (input[0] & 0x180) {
        const W rva = (input[0] & 0x100) ? 0x1320 : 0x174c0;
        normalize(Table, reinterpret_cast<W>(image + rva), 0x10000000u + rva);
    } else normalize(Table, reinterpret_cast<W>(&query), 0xface0001);
    for (W offset : {8u, 0xcu, 0x30u, 0x50u}) {
        const W rva = offset == 8 ? 0x17510 : offset == 0xc ? 0x17570 : offset == 0x30 ? 0x25a0 : 0x1ba0;
        normalize(Table + offset, reinterpret_cast<W>(image + rva), 0x10000000u + rva);
    }
    normalize(OtherTable + 8, reinterpret_cast<W>(&other_notify), 0xface0002);
    if (input[0] & 0x800)
        normalize(DelegateTable, reinterpret_cast<W>(&query), 0xface0001);
    if (input[0] & 0x200)
        normalize(Parent, reinterpret_cast<W>(image + 0x201d4), 0x100201d4u);
    if (field(Child) == NewTable || field(Child) == SecondTable) {
        const W query_address = (input[0] & 0x180)
            ? reinterpret_cast<W>(image + ((input[0] & 0x100) ? 0x1320 : 0x174c0))
            : reinterpret_cast<W>(&query);
        const W marker =
            (input[0] & 0x180) ? 0x10000000u + ((input[0] & 0x100) ? 0x1320 : 0x174c0) : 0xface0001;
        normalize(NewTable, query_address, marker);
        normalize(NewTable + 8, reinterpret_cast<W>(image + 0x17510), 0x10017510u);
        normalize(NewTable + 0xc, reinterpret_cast<W>(image + 0x17570), 0x10017570u);
        normalize(NewTable + 0x30, reinterpret_cast<W>(&dirty), DirtyMarker);
        normalize(NewTable + 0x50, reinterpret_cast<W>(image + 0x1ba0), 0x10001ba0u);
        if (field(Child) == SecondTable) {
            normalize(SecondTable, query_address, marker);
            normalize(SecondTable + 8, reinterpret_cast<W>(image + 0x17510), 0x10017510u);
            normalize(SecondTable + 0xc, reinterpret_cast<W>(image + 0x17570), 0x10017570u);
            normalize(SecondTable + 0x30, reinterpret_cast<W>(&dirty_second), SecondDirtyMarker);
            normalize(SecondTable + 0x50, reinterpret_cast<W>(image + 0x1ba0), 0x10001ba0u);
        }
    }
    for (W offset : {0u, 4u, 8u}) {
        const W rva = offset == 0 ? 0x2057c : offset == 4 ? 0x2053c : 0x2050c;
        normalize(Mesh + offset, reinterpret_cast<W>(image + rva), 0x10000000u + rva);
    }
    std::memcpy(out, memory, Arena * sizeof(W));
    std::memcpy(memory, saved.data(), sizeof(saved));
}
static Reply run() {
    if (input[0] > 0xfff || (input[0] & 0x180) == 0x180 ||
        (input[1] != 0 && input[1] != 0xffffffffu)) std::abort();
    for (W i = 0; i < Arena; ++i) memory[i] = 0xbaad0000u + i;
    for (W object : {Parent, Child}) {
        field(object) = Table; field(object + 4) = 0;
        field(object + 8) = object == Child && (input[0] & 64) ? Parent : 0;
        field(object + 0xc) = 0xffffffffu;
        field(object + 0x10) = object == Parent && !(input[0] & 1) ? List : 0;
        field(object + 0x14) = 0; field(object + 0x18) = object == Parent && !(input[0] & 1) ? 10 : 0;
        field(object + 0x128) = 0; field(object + 0x12c) = 0;
        field(object + 0x140) = object == Parent ? Mesh + 4 : (input[0] & 2) ? Other : 0;
        field(object + 0x158) = 0; field(object + 0x170) = 0;
        if ((input[0] & 0x100) || (input[0] & 0x200)) {
            field(object + 0x198 + 6 * 4) = object;
            field(object + 0x198 + 0xb * 4) = (input[0] & 8) ? 0 : Provider;
            field(object + 0x198 + 0x18 * 4) = (input[0] & 4) ? 0 : Provider;
        }
    }
    field(Table) = (input[0] & 0x180)
        ? reinterpret_cast<W>(image + ((input[0] & 0x100) ? 0x1320 : 0x174c0))
        : reinterpret_cast<W>(&query);
    field(Table + 8) = reinterpret_cast<W>(image + 0x17510);
    field(Table + 0xc) = reinterpret_cast<W>(image + 0x17570);
    field(Table + 0x30) = reinterpret_cast<W>(image + 0x25a0);
    field(Table + 0x50) = reinterpret_cast<W>(image + 0x1ba0);
    if (input[0] & 0x200) field(Parent) = reinterpret_cast<W>(image + 0x201d4);
    if (input[0] & 0x800) {
        field(Parent + 4) = Delegate;
        field(Delegate) = DelegateTable;
        field(DelegateTable) = reinterpret_cast<W>(&query);
    }
    field(Other) = OtherTable; field(OtherTable + 8) = reinterpret_cast<W>(&other_notify);
    field(Mesh) = reinterpret_cast<W>(image + 0x2057c);
    field(Mesh + 4) = reinterpret_cast<W>(image + 0x2053c);
    field(Mesh + 8) = reinterpret_cast<W>(image + 0x2050c);
    field(Mesh + 0x2c4) = Scenes; field(Mesh + 0x2c8) = 0; field(Mesh + 0x2cc) = 4;
    field(Mesh + 0x2d4) = Providers; field(Mesh + 0x2d8) = 0; field(Mesh + 0x2dc) = 4;
    event_count = allocations = q6 = 0; std::memset(events, 0, sizeof(events));
    Reply reply{};
    invoke(0x17580, input[1], reply[0]);
    snapshot(reply.data() + 4 + Events * EventWords);
    reply[2] = event_count;
    invoke((input[0] & 0x200) ? 0x1f80 : 0x17680, 0xffffffffu, reply[1]);
    snapshot(reply.data() + 4 + Events * EventWords + Arena);
    reply[3] = event_count;
    std::memcpy(reply.data() + 4, events, sizeof(events));
    return reply;
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    const HMODULE module = load_gog_animesh_image(argv[1]);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    memory = static_cast<W*>(VirtualAlloc(reinterpret_cast<void*>(Base), Arena * 4,
        MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE));
    if (reinterpret_cast<W>(memory) != Base) {
        const DWORD error = GetLastError();
        MEMORY_BASIC_INFORMATION region{};
        const SIZE_T queried = VirtualQuery(reinterpret_cast<void*>(Base), &region, sizeof(region));
        std::fprintf(stderr, "VirtualAlloc(%p) failed, error=%lu, VirtualQuery=%zu, "
            "region=%p, allocation=%p, size=%zu, state=%lu, protect=%lu\n",
            reinterpret_cast<void*>(Base), error, queried, region.BaseAddress, region.AllocationBase,
            region.RegionSize, region.State, region.Protect);
        return 4;
    }
    for (W site : {0x175aau, 0x175c8u, 0x17690u}) hook(site, 0x19466, reinterpret_cast<W>(&allocate));
    hook(0x175ee, 0x1935d, reinterpret_cast<W>(&release));
    for (W site : {0x1755bu, 0x17596u, 0x17653u, 0x176c0u, 0x176eau}) hook(site, 0x1932a, reinterpret_cast<W>(&report));
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) return 5;
    for (;;) {
        const size_t n = std::fread(input.data(), 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) return 0;
        if (n != sizeof(input)) return 6;
        const Reply reply = run();
        if (std::fwrite(reply.data(), 1, sizeof(reply), stdout) != sizeof(reply)) return 7;
    }
}
