// Standalone x86 oracle for Control.dll RVA 0x2a610.
// Input is 72 bytes, output is 296 bytes. Build with MSVC /arch:IA32.
#include "gog_camera.h"
#include <fcntl.h>
#include <io.h>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "x86 only");
struct Input {
    Word muzzle[3], origin[3], sight[3], initial_direction[3], hit[3];
    Word ray_eax, mxcsr, mode;
};
struct State { Word status, tags; BYTE st[8][10]; Word mxcsr; };
struct Output {
    Word direction[3], al, start[3], end[3], rect[4], hit_header[5];
    Word nodes[2][2], mesh_calls, ray_calls;
    State ray_state, final_state;
    Word cell, filter, minimum;
};
static_assert(sizeof(Input) == 72 && sizeof(State) == 92 && sizeof(Output) == 296, "wire format");

alignas(16) static BYTE host[512], initial[108], final_image[108], ray_image[108];
static Word initial_csr, final_csr, ray_csr, result_eax;
static void* entry;
static Word* cell;
static Word* filter;
static Word* minimum;

static void put16(BYTE* p, unsigned value) {
    p[0] = static_cast<BYTE>(value);
    p[1] = static_cast<BYTE>(value >> 8);
}
static unsigned get16(const BYTE* p) { return p[0] | (unsigned(p[1]) << 8); }
static void state(State& out, const BYTE* image, Word csr) {
    out.status = get16(image + 4);
    out.tags = get16(image + 8);
    std::memcpy(out.st, image + 28, sizeof(out.st));
    out.mxcsr = csr;
}

struct Mesh { Word* vtable; Word* matrix; Output* output; };
static int __stdcall node_matrix(Mesh* mesh, Word node, Word mode, Word** matrix) {
    const Word i = mesh->output->mesh_calls++;
    if (i < 2) {
        mesh->output->nodes[i][0] = node;
        mesh->output->nodes[i][1] = mode;
    }
    *matrix = mesh->matrix;
    return 1;
}
struct World { Word* vtable; const Input* input; Output* output; };
// ECX is the world, EDX is the near endpoint, and the stack contains the far
// endpoint, CRect and raw hit. The callback writes all three hit coordinates.
static int __fastcall ray(World* world, const Word* start, const Word* end,
                          const Word* rect, Word* hit) {
    __asm {
        fnsave ray_image
        stmxcsr ray_csr
        frstor ray_image
    }
    Output& out = *world->output;
    ++out.ray_calls;
    std::memcpy(out.start, start, sizeof(out.start));
    std::memcpy(out.end, end, sizeof(out.end));
    std::memcpy(out.rect, rect, sizeof(out.rect));
    std::memcpy(out.hit_header, hit, sizeof(out.hit_header));
    if (world->input->ray_eax) std::memcpy(hit + 5, world->input->hit, sizeof(world->input->hit));
    return static_cast<int>(world->input->ray_eax);
}

static bool invoke(const Input& input, Output& output) {
    if (input.mode > 2 || ((input.mxcsr & ~0x3fu) != 0x1f80 &&
                           (input.mxcsr & ~0x3fu) != 0x9f80)) return false;
    std::memset(&output, 0, sizeof(output));
    const Input copy = input;
    Word matrix[16] = {0x3f800000,0,0,0, 0,0x3f800000,0,0,
                       0,0,0x3f800000,0, 0,0,0,0x3f800000};
    Word mesh_ops[5] = {};
    mesh_ops[4] = reinterpret_cast<Word>(&node_matrix);
    Mesh mesh{mesh_ops, matrix, &output};
    Word world_ops[8] = {};
    world_ops[7] = reinterpret_cast<Word>(&ray);
    World world{world_ops, &input, &output};
    Word points[2][9] = {};
    std::memcpy(points[0] + 6, input.sight, sizeof(input.sight));
    std::memcpy(points[1] + 3, input.origin, sizeof(input.origin));
    points[0][2] = 0;
    points[1][2] = 1;
    Word table[2][3] = {{reinterpret_cast<Word>(points[0]),0,0},
                        {reinterpret_cast<Word>(points[1]),0,1}};
    Word owner[0x548 / 4] = {};
    owner[0x20 / 4] = reinterpret_cast<Word>(&mesh);
    owner[0x44 / 4] = reinterpret_cast<Word>(&world);
    owner[0x58 / 4] = reinterpret_cast<Word>(table);
    owner[0x53c / 4] = owner[0x540 / 4] = owner[0x544 / 4] = 0x3f800000;
    Word weapon[0x118 / 4] = {};
    weapon[0x3c / 4] = reinterpret_cast<Word>(owner);
    weapon[0x110 / 4] = 0;
    weapon[0x114 / 4] = 1;
    struct Guard { Word before[4], value[3], after[4]; } direction{};
    for (unsigned i = 0; i < 4; ++i) {
        direction.before[i] = 0xa51c0000 + i;
        direction.after[i] = 0xa51c0007 + i;
    }
    std::memcpy(direction.value, input.initial_direction, sizeof(direction.value));
    const Guard guarded = direction;
    std::memset(initial, 0, sizeof(initial));
    put16(initial, 0x007f);
    put16(initial + 4, input.mode == 0 ? 0 : input.mode == 1 ? 0x3800 : 0x3020);
    put16(initial + 8, input.mode == 0 ? 0xffff : input.mode == 1 ? 0x3fff : 0x0fff);
    const BYTE one_half[10] = {0,0,0,0,0,0,0,0xc0,0xff,0x3f};
    const BYTE negative_two_quarters[10] = {0,0,0,0,0,0,0,0x90,0x00,0xc0};
    if (input.mode == 1) std::memcpy(initial + 28, one_half, 10);
    if (input.mode == 2) {
        std::memcpy(initial + 28, negative_two_quarters, 10);
        std::memcpy(initial + 38, one_half, 10);
    }
    initial_csr = input.mxcsr;
    Word* weapon_ptr = weapon;
    const Word* muzzle = input.muzzle;
    Word* direction_ptr = direction.value;
    __asm {
        fxsave host
        frstor initial
        ldmxcsr initial_csr
        mov ecx, weapon_ptr
        push direction_ptr
        push muzzle
        call dword ptr [entry]
        mov result_eax, eax
        fnsave final_image
        stmxcsr final_csr
        fxrstor host
    }
    if (std::memcmp(&input, &copy, sizeof(input)) ||
        std::memcmp(direction.before, guarded.before, sizeof(direction.before)) ||
        std::memcmp(direction.after, guarded.after, sizeof(direction.after)) ||
        output.mesh_calls != 2 || output.ray_calls != 1) return false;
    std::memcpy(output.direction, direction.value, sizeof(output.direction));
    output.al = result_eax & 0xff;
    state(output.ray_state, ray_image, ray_csr);
    state(output.final_state, final_image, final_csr);
    output.cell = *cell;
    output.filter = *filter;
    output.minimum = *minimum;
    return true;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--stdio")) return 1;
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    const auto path = std::filesystem::path(argv[1]) / L"Control.dll";
    auto* control = reinterpret_cast<BYTE*>(load_gog_camera_image(path.c_str(), GogCameraImage::control));
    auto* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control || !ngi) return 3;
    const auto word = [control](unsigned offset) { return *reinterpret_cast<Word*>(control + offset); };
    const auto* fast = reinterpret_cast<const Word*>(word(0x3b0a8));
    HMODULE fast_image = nullptr;
    if (!fast || !GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS |
                                      GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                                    reinterpret_cast<LPCWSTR>(fast), &fast_image) ||
        reinterpret_cast<BYTE*>(fast_image) != ngi) return 4;
    if (fast[0x18 / 4] != reinterpret_cast<Word>(ngi + 0x23fc0) ||
        fast[0x1c / 4] != reinterpret_cast<Word>(ngi + 0x240a0) ||
        fast[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50) ||
        word(0x3b194) != 0x49742400 || word(0x3b37c) != 0x40a00000) {
        std::fprintf(stderr, "fast +18=%08x +1c=%08x +98=%08x ngi=%p constants=%08x/%08x\n",
                     fast[6], fast[7], fast[38], ngi, word(0x3b194), word(0x3b37c));
        return 4;
    }
    // These actual initializers have no external calls. 0x6350 initializes
    // the minimum among other Control tuning values, and 0x2adc0 ORs the
    // loaded filter flags. Neither modifies the FastProc table or code.
    if (word(0x424b4) != 0x42c80000)
        reinterpret_cast<void (__cdecl*)()>(control + 0x6350)();
    reinterpret_cast<void (__cdecl*)()>(control + 0x2adc0)();
    if (word(0x424b4) != 0x42c80000) return 5;
    entry = control + 0x2a610;
    cell = reinterpret_cast<Word*>(ngi + 0x3722c);
    filter = reinterpret_cast<Word*>(control + 0x48260);
    minimum = reinterpret_cast<Word*>(control + 0x424b4);
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    Input input;
    while (true) {
        const auto n = std::fread(&input, 1, sizeof(input), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(input)) return 6;
        Output output;
        if (!invoke(input, output) || std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 7;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(control));
    return std::fflush(stdout) ? 8 : 0;
}
