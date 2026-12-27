#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Registers = std::array<BYTE, 80>;
using Image = std::array<BYTE, 108>;
static_assert(sizeof(void*) == 4);

template<class T> static T get(const BYTE* p, unsigned offset) {
    T value;
    std::memcpy(&value, p + offset, sizeof(value));
    return value;
}
template<class T> static void put(BYTE* p, unsigned offset, const T& value) {
    std::memcpy(p + offset, &value, sizeof(value));
}

struct Fp {
    uint16_t control, status, tags, reserved;
    Registers registers;
};
struct Request {
    Word operation, kind, now, enabled, world, world_now, world_enabled;
    Word phase_eax, phase_now, phase_enabled;
    uint16_t status, tags;
    Registers registers;
};
struct Response {
    Word eax, now, enabled, world_calls, phase_calls, phase_argument;
    Word phase_seen_now, phase_seen_enabled;
    Fp fp;
};
static_assert(sizeof(Request) == 124);
static_assert(sizeof(Response) == 120);

static const Request* request;
static Response* response;
static BYTE* current_owner;
static std::array<Word, 15> world_table;
struct World { Word* table; };
static World world_object;

static Word __stdcall get_world(World* world) {
    if (world != &world_object) ExitProcess(20);
    ++response->world_calls;
    put(current_owner, 0xe4, request->world_now);
    put(current_owner, 0xe0, static_cast<BYTE>(request->world_enabled));
    return request->world;
}
static void __declspec(naked) world_entry() {
    __asm {
        push dword ptr [esp+4]
        call get_world
        ret 4
    }
}
static Word __stdcall update_phase(BYTE* owner, Word argument) {
    if (owner != current_owner) ExitProcess(21);
    ++response->phase_calls;
    response->phase_argument = argument;
    response->phase_seen_now = get<Word>(owner, 0xe4);
    response->phase_seen_enabled = get<BYTE>(owner, 0xe0);
    put(owner, 0xe4, request->phase_now);
    put(owner, 0xe0, static_cast<BYTE>(request->phase_enabled));
    return request->phase_eax;
}
static void __declspec(naked) phase_entry() {
    __asm {
        push dword ptr [esp+4]
        push ecx
        call update_phase
        ret 4
    }
}

// Redirect only the direct +0x59a0 call in this private oracle process.
struct PhaseCall {
    BYTE* site;
    std::array<BYTE, 5> original;
    bool installed{};
    explicit PhaseCall(BYTE* image) : site(image + 0x7d4a) {
        if (site[0] != 0xe8) return;
        std::memcpy(original.data(), site, original.size());
        if (site + 5 + get<int32_t>(site, 1) != image + 0x59a0) return;
        DWORD protection;
        if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &protection)) return;
        const auto relative = static_cast<Word>(reinterpret_cast<Word>(&phase_entry)
            - reinterpret_cast<Word>(site + 5));
        put(site, 1, relative);
        FlushInstructionCache(GetCurrentProcess(), site, 5);
        DWORD unused;
        VirtualProtect(site, 5, protection, &unused);
        installed = true;
    }
    ~PhaseCall() {
        if (!installed) return;
        DWORD protection;
        if (!VirtualProtect(site, 5, PAGE_EXECUTE_READWRITE, &protection)) return;
        std::memcpy(site, original.data(), original.size());
        FlushInstructionCache(GetCurrentProcess(), site, 5);
        DWORD unused;
        VirtualProtect(site, 5, protection, &unused);
    }
};

static Word __declspec(noinline) invoke(const BYTE* method, BYTE* owner, Word argument,
                                        Word selector, const BYTE* fp_in, BYTE* fp_out) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word result;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, fp_in
        frstor [eax]
        push argument
        mov edx, selector
        mov ecx, owner
        call method
        mov result, eax
        mov eax, fp_out
        fnsave [eax]
        mov eax, context
        fxrstor [eax]
    }
    return result;
}

static bool run(BYTE* control, BYTE* world, const Request& input, Response& out) {
    if (input.operation > 1 || input.enabled > 255 || input.world_enabled > 255
        || input.phase_enabled > 255) return false;
    alignas(16) std::array<BYTE, 0x700> owner;
    owner.fill(0xa5);
    current_owner = owner.data();
    request = &input;
    response = &out;
    world_table.fill(0);
    world_table[0x38 / 4] = reinterpret_cast<Word>(&world_entry);
    world_object.table = world_table.data();
    put(owner.data(), 0x40, reinterpret_cast<Word>(&world_object));
    put(owner.data(), 0xe4, input.now);
    put(owner.data(), 0xe0, static_cast<BYTE>(input.enabled));
    auto expected_owner = owner;
    Image fp_in{}, fp_out{};
    put(fp_in.data(), 0, uint16_t{0x007f});
    put(fp_in.data(), 4, input.status);
    put(fp_in.data(), 8, input.tags);
    put(fp_in.data(), 28, input.registers);
    if (input.operation == 0) {
        Word kind = input.kind;
        out.eax = invoke(control + 0x7830, owner.data(), reinterpret_cast<Word>(&kind),
                         0x15, fp_in.data(), fp_out.data());
        out.now = get<Word>(owner.data(), 0xe4);
        out.enabled = get<BYTE>(owner.data(), 0xe0);
        if (out.world_calls) {
            put(expected_owner.data(), 0xe4, input.world_now);
            put(expected_owner.data(), 0xe0, static_cast<BYTE>(input.world_enabled));
        }
        if (out.phase_calls) {
            put(expected_owner.data(), 0xe4, input.phase_now);
            put(expected_owner.data(), 0xe0, static_cast<BYTE>(input.phase_enabled));
        }
    } else {
        auto* game_ms = world + 0x32a38;
        const Word old = get<Word>(game_ms, 0);
        put(game_ms, 0, input.world);
        out.eax = invoke(world + 0x7a30, owner.data(), 0, 0, fp_in.data(), fp_out.data());
        put(game_ms, 0, old);
        out.now = input.now;
        out.enabled = input.enabled;
    }
    out.fp.control = get<uint16_t>(fp_out.data(), 0);
    out.fp.status = get<uint16_t>(fp_out.data(), 4);
    out.fp.tags = get<uint16_t>(fp_out.data(), 8);
    out.fp.registers = get<Registers>(fp_out.data(), 28);
    return owner == expected_owner && out.world_calls <= 1 && out.phase_calls <= out.world_calls;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 2;
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    auto* world = reinterpret_cast<BYTE*>(GetModuleHandleW(L"World3D.dll"));
    if (!control || !world) return 3;
    PhaseCall patch(control);
    if (!patch.installed) return 4;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    Request input;
    for (;;) {
        const auto count = std::fread(&input, 1, sizeof(input), stdin);
        if (!count && std::feof(stdin)) break;
        if (count != sizeof(input)) return 6;
        Response out{};
        if (!run(control, world, input, out)) return 7;
        if (std::fwrite(&out, sizeof(out), 1, stdout) != 1) return 8;
    }
    return std::fflush(stdout) == 0 ? 0 : 9;
}
