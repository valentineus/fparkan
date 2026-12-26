// Control.dll RVAs 0x14780 and 0x3600. Build from the project root with x86 MSVC.
// cl /nologo /std:c++20 /EHsc /W4 /WX /O2 /MT /arch:IA32 tools\oracle\control_body_rotation.cpp /Fo:target\oracle\control-body-rotation.obj /Fe:target\oracle\control-body-rotation.exe
#include "gog_camera.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = uint32_t;
using Body = std::array<Word, 109>;
using Profile = std::array<Word, 27>;
using Fpu = std::array<BYTE, 108>;

struct Request {
    Body state;
    std::array<Word, 9> commands;
    Profile base_profile, active_profile;
    Word leaf, dt, bypass, flag618, flag65c, mxcsr, normalize_cell;
    Fpu environment;
    Word error;
};

struct Response {
    Body state;
    std::array<Word, 9> commands;
    Word mxcsr, normalize_cell;
    Fpu environment;
    Word error;
};

static_assert(sizeof(void*) == 4);
static_assert(sizeof(Request) == 828);
static_assert(sizeof(Response) == 592);

#pragma optimize("y", off)
static void __declspec(noinline) invoke(const BYTE* entry, unsigned* state, unsigned* commands, Word dt,
                                        Word bypass, const BYTE* input, BYTE* output, Word* mxcsr) {
    alignas(16) BYTE host[512];
    auto* context = host;
    Word original_sp;
    __asm {
        mov eax, context
        fxsave [eax]
        mov eax, input
        frstor [eax]
        mov eax, mxcsr
        ldmxcsr [eax]
        mov original_sp, esp
        and esp, 0FFFFFFF0h
        mov eax, bypass
        test eax, 10000h
        jz args_ready
        jmp aligned_args
    args_ready:
        sub esp, 4
    aligned_args:
        and eax, 0FFh
        push eax
        push dt
        push commands
        mov ecx, state
        call entry
        mov esp, original_sp
        mov edx, output
        fnsave [edx]
        mov edx, mxcsr
        stmxcsr [edx]
        mov edx, context
        fxrstor [edx]
    }
}
#pragma optimize("", on)

static bool run(const BYTE* control, Word* normalize_cell, Request& input, Response& output) {
    if (input.environment[0] != 0x7f || input.environment[1] ||
        (input.environment[5] & 0x80) || (input.environment[4] & 0x80) ||
        (input.mxcsr & ~0xe03fu) != 0x1f80) return false;
    alignas(16) std::array<BYTE, 0x670> storage;
    storage.fill(0xa5);
    const auto owner_offset = (input.bypass >> 8) & 0xf;
    if ((owner_offset & 3) != 0) return false;
    auto* owner = storage.data() + owner_offset;
    const auto base_profile = input.base_profile;
    const auto active_profile = input.active_profile;
    output.state = input.state;
    output.commands = input.commands;
    output.state[1] = reinterpret_cast<Word>(owner);
    output.state[0x1ac / 4] = reinterpret_cast<Word>(input.base_profile.data());
    output.state[0x1b0 / 4] = reinterpret_cast<Word>(input.active_profile.data());
    auto* state = reinterpret_cast<Word*>(owner + 0x1b4);
    auto* commands = reinterpret_cast<Word*>(owner + 0x100);
    std::memcpy(state, output.state.data(), sizeof(Body));
    std::memcpy(commands, input.commands.data(), sizeof(input.commands));
    owner[0x618] = static_cast<BYTE>(input.flag618);
    owner[0x65c] = static_cast<BYTE>(input.flag65c);
    auto expected_storage = storage;
    const auto old_cell = *normalize_cell;
    const auto error = reinterpret_cast<Word*>(const_cast<BYTE*>(control) + 0x4957c);
    const auto old_error = *error;
    *normalize_cell = input.normalize_cell;
    *error = input.error;
    output.mxcsr = input.mxcsr;
    invoke(control + 0x14780, state, commands, input.dt, input.bypass, input.environment.data(),
           output.environment.data(), &output.mxcsr);
    std::memcpy(expected_storage.data() + owner_offset + 0x1b4, state, sizeof(Body));
    const bool storage_ok = storage == expected_storage && input.base_profile == base_profile &&
                            input.active_profile == active_profile;
    // FNSAVE's instruction/data pointers and reserved words are process-local.
    for (const auto offset : {2, 6, 10}) {
        output.environment[offset] = 0;
        output.environment[offset + 1] = 0;
    }
    std::memset(output.environment.data() + 12, 0, 16);
    output.normalize_cell = *normalize_cell;
    output.error = *error;
    *normalize_cell = old_cell;
    *error = old_error;
    for (const auto offset : {4, 0x1ac, 0x1b0}) {
        if (state[offset / 4] != output.state[offset / 4]) return false;
        state[offset / 4] = input.state[offset / 4];
    }
    std::memcpy(output.state.data(), state, sizeof(Body));
    std::memcpy(output.commands.data(), commands, sizeof(output.commands));
    return storage_ok && owner[0x618] == static_cast<BYTE>(input.flag618) &&
           owner[0x65c] == static_cast<BYTE>(input.flag65c);
}

static int vector_batch(const BYTE* control) {
    using Constructor = Word* (__thiscall*)(Word*, Word, Word, Word);
    const auto construct = reinterpret_cast<Constructor>(control + 0x3600);
    std::array<Word, 3> request;
    for (;;) {
        const size_t n = std::fread(request.data(), 1, sizeof(request), stdin);
        if (!n && std::feof(stdin)) break;
        if (n != sizeof(request)) return 12;
        std::array<Word, 5> result{0x01234567, 0, 0, 0, 0x89abcdef};
        auto* dst = result.data() + 1;
        if (construct(dst, request[0], request[1], request[2]) != dst) return 13;
        if (std::fwrite(result.data(), sizeof(result), 1, stdout) != 1) return 14;
    }
    return std::fflush(stdout) == 0 ? 0 : 15;
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && argc != 3) return 2;
    const auto control = reinterpret_cast<const BYTE*>(load_gog_camera_image(argv[1], GogCameraImage::control));
    const auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
    if (!control || !ngi) return 3;
    const auto table = *reinterpret_cast<const BYTE* const*>(control + 0x3b0a8);
    if (!table || *reinterpret_cast<const BYTE* const*>(table + 0x10) != ngi + 0x1c540 ||
        *reinterpret_cast<const BYTE* const*>(table + 0x3c) != ngi + 0x17d70 ||
        *reinterpret_cast<const Word*>(control + 0x41390) != 0x2694 ||
        *reinterpret_cast<const Word*>(control + 0x43988) != 0x40c90fdb ||
        *reinterpret_cast<const Word*>(control + 0x43a64) != 0x3e22f983 ||
        *reinterpret_cast<const Word*>(control + 0x43ab0) != 0x3f800000 ||
        *reinterpret_cast<const Word*>(control + 0x43ab4) != 0x3f800000 ||
        *reinterpret_cast<const Word*>(control + 0x43ab8) != 0x3f800000) return 11;
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 4;
    if (argc == 3 && !std::wcscmp(argv[2], L"--vector")) return vector_batch(control);
    FILE* input = stdin;
    if (argc == 3 && (_wfopen_s(&input, argv[2], L"rb") || !input)) return 10;
    Request request;
    for (;;) {
        const auto count = std::fread(&request, 1, sizeof(request), input);
        if (!count && std::feof(input)) break;
        if (count != sizeof(request) || request.leaf != 0x14780) return 5;
        Response response{};
        if (!run(control, reinterpret_cast<Word*>(ngi + 0x3722c), request, response)) return 7;
        if (std::fwrite(&response, sizeof(response), 1, stdout) != 1) return 8;
    }
    if (input != stdin) std::fclose(input);
    return std::fflush(stdout) == 0 ? 0 : 9;
}
