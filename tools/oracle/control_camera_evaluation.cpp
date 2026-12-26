// Control.dll RVA 0x234c0 with both CPT queries and the original Ngi32 dispatch.
// From the repository root in an x86 Native Tools command prompt
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\control_camera_evaluation.cpp /Fo:target\oracle\control-camera-evaluation.obj /Fe:target\oracle\control-camera-evaluation.exe
// The executable takes the path to Control.dll, reads 372-byte little-endian
// requests from stdin, and writes one 340-byte response per request on stdout.

#include "control_camera_motion.h"
#include <fcntl.h>
#include <io.h>

struct PointRecord {
    Word node, position[3], direction[3];
};
struct Request {
    Word clock, mode, phase[2], has_receiver, flags, mxcsr, cell, status, tags;
    Word motion[14], scale[3];
    PointRecord points[2];
    Word matrices[2][16];
    BYTE registers[80];
};
struct ResponseEvent {
    Word kind, argument, status, offset[3];
};
struct Response {
    Word motion[14], count;
    ResponseEvent events[5];
    Word mxcsr, cell, status, tags, published[16];
    BYTE registers[80];
};
static_assert(sizeof(Request) == 372 && offsetof(Request, registers) == 292);
static_assert(sizeof(Response) == 340 && offsetof(Response, registers) == 260);

// Receiver 2 supplies interface 8 even though the query returns zero.
// Its flag getter changes the owner clock before motion is evaluated.
static Word __fastcall query_with_zero_result(Object* self, Word mode, Object** out) {
    get_flags(self, mode, out);
    return 0;
}
static Word __stdcall enabled_and_advance_clock(Object* self) {
    const Word flags = enabled(self);
    write(fixture.owner, 0xe4, 0x44fa0000); // 2000 ms
    return flags;
}

static void initialize_control(BYTE* image) {
    alignas(16) BYTE host[512];
    const unsigned short cw = 0x007f;
    __asm {
        fxsave host
        fninit
        fldcw cw
        mov eax, image
        add eax, 240c0h
        call eax
        mov eax, image
        add eax, 240e0h
        call eax
        fxrstor host
    }
}

static bool run(BYTE* image, Word& length_cell, const Request& request, Response& result) {
    if (request.has_receiver > 2 || (request.status & 0xffff8080) ||
        (request.tags & 0xffff0000) ||
        ((request.mxcsr & ~0x3fu) != 0x1f80 && (request.mxcsr & ~0x3fu) != 0x9f80)) return false;
    setup_fixture(request.points[0].node, request.points[1].node);
    write(fixture.device, 0x50, request.mode);
    write(fixture.device, 0x94, request.phase[0]);
    write(fixture.device, 0x98, request.phase[1]);
    if (!request.has_receiver) pointer(fixture.device, 0x38, nullptr);
    if (request.has_receiver == 2) {
        fixture.receiver_table[0] = reinterpret_cast<Word>(&query_with_zero_result);
        fixture.flag_table[0x50 / 4] = reinterpret_cast<Word>(&enabled_and_advance_clock);
    }
    fixture.flag_bits = request.flags;
    write(fixture.owner, 0xe4, request.clock);
    std::memcpy(fixture.device + 0xa0, request.motion, sizeof(request.motion));
    std::memcpy(fixture.owner + 0x53c, request.scale, sizeof(request.scale));
    std::memcpy(fixture.matrices, request.matrices, sizeof(request.matrices));
    for (unsigned i = 0; i < 2; ++i) {
        const auto& point = request.points[i];
        std::memcpy(fixture.types[i + 2] + 0x0c, point.position, sizeof(point.position));
        std::memcpy(fixture.types[i + 2] + 0x18, point.direction, sizeof(point.direction));
    }

    BYTE before_device[sizeof(fixture.device)], before_owner[sizeof(fixture.owner)];
    std::memcpy(before_device, fixture.device, sizeof(before_device));
    std::memcpy(before_owner, fixture.owner, sizeof(before_owner));
    Record record{};
    current = &record;
    valid = true;
    Word csr = request.mxcsr;
    const Word old_length = length_cell;
    length_cell = request.cell;
    alignas(16) BYTE host[512];
    alignas(16) FLOATING_SAVE_AREA start{}, end{};
    start.ControlWord = 0x007f;
    start.StatusWord = request.status;
    start.TagWord = request.tags;
    std::memcpy(start.RegisterArea, request.registers, sizeof(request.registers));
    __asm {
        fxsave host
        frstor start
        ldmxcsr csr
    }
    using Eval = void (__thiscall*)(void*, Word);
    reinterpret_cast<Eval>(image + 0x234c0)(fixture.device, 0);
    __asm {
        stmxcsr csr
        fnsave end
        fxrstor host
    }
    current = nullptr;
    result.cell = length_cell;
    length_cell = old_length;

    std::memcpy(result.motion, fixture.device + 0xa0, sizeof(result.motion));
    result.count = record.count;
    result.mxcsr = csr;
    result.status = end.StatusWord & 0xffff;
    result.tags = end.TagWord & 0xffff;
    std::memcpy(result.registers, end.RegisterArea, sizeof(result.registers));
    if (record.count > 5) return false;
    for (unsigned i = 0; i < record.count; ++i) {
        const Event& event = record.events[i];
        auto& out = result.events[i];
        out.kind = event.kind;
        out.argument = event.argument;
        out.status = event.status;
        std::memcpy(out.offset, event.offset, sizeof(out.offset));
        if (event.kind == 4)
            std::memcpy(result.published, event.matrix, sizeof(result.published));
    }
    std::memcpy(before_device + 0xbc, fixture.device + 0xbc, 12);
    if (request.has_receiver == 2) write(before_owner, 0xe4, 0x44fa0000);
    return valid && !std::memcmp(before_device, fixture.device, sizeof(before_device)) &&
           !std::memcmp(before_owner, fixture.owner, sizeof(before_owner));
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    const auto control = load_gog_camera_image(argv[1], GogCameraImage::control);
    BYTE* image = reinterpret_cast<BYTE*>(control);
    BYTE* ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!image || !ngi) return 2;
    const auto* fast = *reinterpret_cast<Word**>(image + 0x3b0a8);
    if (!fast || fast[0x18 / 4] != reinterpret_cast<Word>(ngi + 0x23fc0) ||
        fast[0x1c / 4] != reinterpret_cast<Word>(ngi + 0x240a0) ||
        fast[0x10 / 4] != reinterpret_cast<Word>(ngi + 0x1c540) ||
        fast[0x3c / 4] != reinterpret_cast<Word>(ngi + 0x17d70) ||
        fast[0x98 / 4] != reinterpret_cast<Word>(ngi + 0x1df50)) return 3;
    auto& length = *reinterpret_cast<Word*>(ngi + 0x3722c);
    initialize_control(image);
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0)
        return 4;
    Request request;
    while (const size_t read = std::fread(&request, 1, sizeof(request), stdin)) {
        Response response{};
        if (read != sizeof(request) || !run(image, length, request, response))
            return 5;
        if (std::fwrite(&response, 1, sizeof(response), stdout) != sizeof(response))
            return 6;
    }
    return std::ferror(stdin) || std::fflush(stdout) ? 7 : 0;
}
