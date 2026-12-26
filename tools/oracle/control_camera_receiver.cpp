// Control.dll tag 4 constructor, registration and mode command.
// Build from an x86 Native Tools prompt
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\control_camera_receiver.cpp /Fo:target\oracle\control-camera-receiver.obj /Fe:target\oracle\control-camera-receiver.exe
// The executable takes Control.dll and processes fixed-size binary packets on
// stdin/stdout. Pointers in the packets are fixture tokens.
#include "gog_camera.h"
#include <array>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using Image = std::array<BYTE, 0xdc>;
using Matrix = std::array<Word, 16>;
using Projection = std::array<Word, 8>;
static_assert(sizeof(void*) == 4);

constexpr Word wrapper_token = 0x10101010, camera_token = 0x20202020;
constexpr Word owner_token = 0x30303030, mesh_token = 0x40404040;
constexpr Word scene_token = 0x50505050, other_scene_token = 0x51515151;
constexpr Word other_camera_token = 0x21212121;
constexpr Word third_camera_token = 0x22222222, other_wrapper_token = 0x11111111;
constexpr unsigned event_words = 14, max_events = 12;

struct Request {
    Word operation, kind, suspended, create_ok, query_eax, setter_eax;
    Word command, mutations, mutation_value, reserved;
    Image device;
    Projection projection;
    Word flags[3], status, tags;
    BYTE registers[80];
};
struct Response {
    Word eax, count, events[max_events][event_words];
    Word flags[3], suspended, scene;
    Image device;
    Word status, tags;
    BYTE registers[80];
};
static_assert(sizeof(Request) == 392 && sizeof(Response) == 1008);

struct Interface { Word* table; };
static BYTE *control, *terrain;
static std::array<Word, 0x90 / 4> wrapper_table, camera_table, scene_table, mesh_table;
static Interface wrapper{wrapper_table.data()}, scene{scene_table.data()};
static Interface other_wrapper{wrapper_table.data()};
static Interface other_scene{scene_table.data()}, mesh{mesh_table.data()};
alignas(16) static std::array<BYTE, 0x1a4> camera, other_camera, third_camera;
alignas(16) static Image device;
alignas(16) static std::array<BYTE, 0x680> owner;
static const Request* input;
static Response* output;

template<class T> static Word address(T p) { return reinterpret_cast<Word>(p); }
static Word read(const BYTE* p, unsigned offset) {
    Word value;
    std::memcpy(&value, p + offset, 4);
    return value;
}
static void write(BYTE* p, unsigned offset, Word value) {
    std::memcpy(p + offset, &value, 4);
}
static void check(bool ok, const char* message) {
    if (!ok) {
        std::fprintf(stderr, "camera receiver fixture: %s\n", message);
        std::exit(8);
    }
}
static Word token(Word ptr) {
    if (!ptr) return 0;
    if (ptr == address(&wrapper)) return wrapper_token;
    if (ptr == address(&other_wrapper)) return other_wrapper_token;
    if (ptr == address(camera.data())) return camera_token;
    if (ptr == address(other_camera.data())) return other_camera_token;
    if (ptr == address(third_camera.data())) return third_camera_token;
    if (ptr == address(&scene)) return scene_token;
    if (ptr == address(&other_scene)) return other_scene_token;
    if (ptr == address(&mesh)) return mesh_token;
    check(false, "unknown pointer");
    return 0;
}
static Word pointer(Word value) {
    switch (value) {
    case 0: return 0;
    case wrapper_token: return address(&wrapper);
    case other_wrapper_token: return address(&other_wrapper);
    case camera_token: return address(camera.data());
    case other_camera_token: return address(other_camera.data());
    case third_camera_token: return address(third_camera.data());
    case scene_token: return address(&scene);
    case other_scene_token: return address(&other_scene);
    default: check(false, "unknown token"); return 0;
    }
}
// Event payloads have nine words. The final four words record the device
// state visible at the callback boundary.
static void event(Word code, const Word* values, unsigned count) {
    check(output->count < max_events && count <= 9, "event capacity");
    auto& e = output->events[output->count++];
    e[0] = code;
    for (unsigned i = 0; i < count; ++i) e[i + 1] = values[i];
    e[10] = token(read(device.data(), 0x38));
    e[11] = token(read(device.data(), 0xd8));
    e[12] = read(device.data(), 0x34);
    e[13] = read(device.data(), 0x50);
}
static void event1(Word code, Word a) { event(code, &a, 1); }
static void event2(Word code, Word a, Word b) {
    const Word args[]{a, b};
    event(code, args, 2);
}
static Word __fastcall kind(Interface* self) {
    event1(1, token(address(self)));
    if (input->mutations & 1) write(device.data(), 0x38, 0);
    if (input->mutations & 2) owner[0x618] = static_cast<BYTE>(input->mutation_value);
    if (input->mutations & 4) write(owner.data(), 0x1c, address(&other_scene));
    return input->kind;
}
static Interface* __stdcall create(Word type, Word a, Word b, Interface* scene_arg,
                                     Word index, const Matrix* matrix, Word flags) {
    check(matrix != nullptr && *matrix == *reinterpret_cast<Matrix*>(control + 0x47750),
          "creation matrix");
    const Word args[]{type, a, b, token(address(scene_arg)), index, flags};
    event(2, args, 6);
    return input->create_ok ? &wrapper : nullptr;
}
static Word __stdcall destroy(Interface* self, Word flags) {
    event2(3, token(address(self)), flags);
    return 0xadcafe55;
}
static Word __fastcall query(Interface* self, Word iid, BYTE** out) {
    check((self == &wrapper || self == &other_wrapper) && iid == 8 && out, "query arguments");
    event2(4, token(address(self)), iid);
    *out = camera.data();
    if (input->mutations & 8) write(device.data(), 0x5c, input->mutation_value);
    return input->query_eax;
}
static void __stdcall scalar(BYTE* self, Word value) {
    event2(5, token(address(self)), value);
    if (input->mutations & 16) write(device.data(), 0xd8, address(other_camera.data()));
}
static void __stdcall projection(BYTE* self, Projection* value) {
    event1(6, token(address(self)));
    *value = input->projection;
    if (input->mutations & 32) {
        write(device.data(), 0xd8, address(third_camera.data()));
    }
    if (input->mutations & 512) {
        write(device.data(), 0x54, input->mutation_value);
    }
}
static void __stdcall set_projection(BYTE* self, const Projection* value) {
    Word args[9]{token(address(self))};
    std::memcpy(args + 1, value->data(), sizeof(Projection));
    event(7, args, 9);
    if (input->mutations & 64) write(device.data(), 0xd8, address(other_camera.data()));
}
static Word __stdcall add(Interface* self, BYTE* camera_arg) {
    event2(8, token(address(self)), token(address(camera_arg)));
    if (input->mutations & 128) owner[0x618] = 1;
    return 0xaaaaaaaa;
}
static Word __stdcall remove_camera(Interface* self, BYTE* camera_arg) {
    event2(9, token(address(self)), token(address(camera_arg)));
    if (input->mutations & 256) write(device.data(), 0x38, address(&other_wrapper));
    return 0xbbbbbbbb;
}
static Word __stdcall flags(BYTE* self) {
    event1(10, token(address(self)));
    using Getter = Word (__stdcall*)(BYTE*);
    return reinterpret_cast<Getter>(terrain + 0x4f760)(self);
}
static Word __stdcall set_flags(BYTE* self, Word value) {
    event2(11, token(address(self)), value);
    write(self, 0x164, value);
    return input->setter_eax;
}
static void setup() {
    wrapper_table[0] = address(&query);
    scene_table[0x2c / 4] = address(&kind);
    mesh_table[0x84 / 4] = address(&add);
    mesh_table[0x8c / 4] = address(&remove_camera);
    camera_table[0x18 / 4] = address(&set_projection);
    camera_table[0x1c / 4] = address(&projection);
    camera_table[0x34 / 4] = address(&set_flags);
    camera_table[0x50 / 4] = address(&flags);
    camera_table[0x8c / 4] = address(&scalar);
    write(camera.data(), 0, address(camera_table.data()));
    write(other_camera.data(), 0, address(camera_table.data()));
    write(third_camera.data(), 0, address(camera_table.data()));
}
static void run(const Request& request, Response& result) {
    input = &request;
    output = &result;
    check(request.operation <= 3 && request.suspended <= 255 &&
          !(request.status & 0xffff8080) && !(request.tags & 0xffff0000),
          "invalid input");
    device = request.device;
    camera.fill(0);
    other_camera.fill(0);
    third_camera.fill(0);
    write(camera.data(), 0, address(camera_table.data()));
    write(other_camera.data(), 0, address(camera_table.data()));
    write(third_camera.data(), 0, address(camera_table.data()));
    write(camera.data(), 0x164, request.flags[0]);
    write(other_camera.data(), 0x164, request.flags[1]);
    write(third_camera.data(), 0x164, request.flags[2]);
    owner.fill(0);
    write(owner.data(), 0x1c, address(&scene));
    owner[0x618] = static_cast<BYTE>(request.suspended);
    if (request.operation == 1 || request.operation == 2) {
        write(device.data(), 0, address(control + 0x3c720));
        write(device.data(), 0x18, address(control + 0x3c568));
        write(device.data(), 0x38, pointer(read(device.data(), 0x38)));
        write(device.data(), 0x3c, address(owner.data()));
        write(device.data(), 0x40, address(&mesh));
        write(device.data(), 0xd8, pointer(read(device.data(), 0xd8)));
    }

    alignas(16) BYTE host[512];
    alignas(16) FLOATING_SAVE_AREA start{}, end{};
    start.ControlWord = 0x007f;
    start.StatusWord = request.status;
    start.TagWord = request.tags;
    std::memcpy(start.RegisterArea, request.registers, 80);
    __asm {
        fxsave host
        frstor start
    }
    if (request.operation == 0 || request.operation == 3) {
        using Constructor = BYTE* (__thiscall*)(BYTE*);
        const auto entry = request.operation == 0 ? 0x233d0 : 0x218b0;
        const auto ptr = reinterpret_cast<Constructor>(control + entry)(device.data());
        check(ptr == device.data(), "constructor result");
    } else if (request.operation == 1) {
        using Register = void (__thiscall*)(BYTE*);
        reinterpret_cast<Register>(control + 0x238b0)(device.data());
    } else {
        using Set = Word (__thiscall*)(BYTE*, Word);
        result.eax = reinterpret_cast<Set>(control + 0x23a00)(device.data(), request.command);
        if ((request.command & 0xf000) && read(device.data(), 0x38) && owner[0x618])
            result.eax = token(result.eax);
    }
    __asm {
        fnsave end
        fxrstor host
    }
    result.status = end.StatusWord & 0xffff;
    result.tags = end.TagWord & 0xffff;
    std::memcpy(result.registers, end.RegisterArea, 80);
    result.flags[0] = read(camera.data(), 0x164);
    result.flags[1] = read(other_camera.data(), 0x164);
    result.flags[2] = read(third_camera.data(), 0x164);
    result.suspended = owner[0x618];
    result.scene = token(read(owner.data(), 0x1c));
    result.device = device;
    write(result.device.data(), 0, read(device.data(), 0) - address(control));
    write(result.device.data(), 0x18, read(device.data(), 0x18) - address(control));
    if (request.operation == 1 || request.operation == 2) {
        for (unsigned offset : {0x38u, 0xd8u})
            write(result.device.data(), offset, token(read(device.data(), offset)));
        write(result.device.data(), 0x3c, owner_token);
        write(result.device.data(), 0x40, mesh_token);
    }
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    control = reinterpret_cast<BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    terrain = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Terrain.dll"));
    if (!control || !terrain) return 2;
    setup();
    using Init = void (__cdecl*)();
    reinterpret_cast<Init>(control + 0x24110)();
    DWORD old, temporary;
    auto* imports = reinterpret_cast<Word*>(control + 0x3b0d4);
    if (!VirtualProtect(imports, 8, PAGE_READWRITE, &old)) return 3;
    imports[0] = address(&create);
    imports[1] = address(&destroy);
    if (!VirtualProtect(imports, 8, old, &temporary)) return 3;
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 4;
    Request request;
    while (const size_t bytes = std::fread(&request, 1, sizeof(request), stdin)) {
        Response result{};
        if (bytes != sizeof(request)) return 5;
        run(request, result);
        if (std::fwrite(&result, 1, sizeof(result), stdout) != sizeof(result)) return 6;
    }
    return std::ferror(stdin) || std::fflush(stdout) ? 7 : 0;
}
