// Independent 32-bit Control.dll camera-selector oracle.
// From an x86 Native Tools prompt at the repository root
// cl /nologo /std:c++17 /EHsc /W4 /WX /O2 /arch:IA32 tools\oracle\control_camera.cpp /Fo:target\oracle\control-camera.obj /Fe:target\oracle\control-camera.exe
// Run the ignored camera_matrix_matches_original test in fparkan-x87.
// FPARKAN_CONTROL_CAMERA_ORACLE may override the executable path.
// Binary stdin and stdout contain consecutive 43-word little-endian packets.

#include "gog_camera.h"
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4, "The original requires an x86 process.");

static void* selector_entry;
static Word published, publication_selector, result[16];
alignas(16) static unsigned char host_state[512], before_state[512], after_state[512];
static unsigned short control_word = 0x007f;
static Word mxcsr = 0x1f80;

static LONG WINAPI fault(EXCEPTION_POINTERS* exception) {
    std::fprintf(stderr, "camera oracle fault %08lx at %p (exe %p, Control %p, ebx %08lx, ebp %08lx, esp %08lx)\n",
                 exception->ExceptionRecord->ExceptionCode,
                 exception->ExceptionRecord->ExceptionAddress,
                 GetModuleHandleW(nullptr), GetModuleHandleW(L"Control.dll"),
                 exception->ContextRecord->Ebx, exception->ContextRecord->Ebp,
                 exception->ContextRecord->Esp);
    return EXCEPTION_EXECUTE_HANDLER;
}

static void __stdcall publish(void*, Word selector, const Word* matrix) {
    ++published;
    publication_selector = selector;
    for (unsigned i = 0; i < 16; ++i) result[i] = matrix[i];
}

struct Inputs {
    const Word* controller;
    const Word* basis;
};

// Recreate the saved ESI and the copied basis at the selector's entry.
__declspec(naked) static void __stdcall enter_selector(const Inputs*) {
    __asm {
        mov eax, [esp+4]
        sub esp, 170h
        push ebx
        mov ebx, [eax]
        mov edx, [eax+4]
        push esi
        push edi
        mov esi, edx
        lea edi, [esp+9Ch]
        mov ecx, 10h
        rep movsd
        pop edi
        jmp dword ptr [selector_entry]
    }
}

// Fix the stack alignment independently of the C++ caller.
__declspec(naked) static Word __stdcall aligned_selector(const Inputs*) {
    __asm {
        push ebp
        mov ebp, esp
        push ebx
        and esp, 0FFFFFFF0h
        mov ebx, 13579BDFh
        push dword ptr [ebp+8]
        call enter_selector
        cmp ebx, 13579BDFh
        sete al
        movzx eax, al
        mov ebx, [ebp-4]
        mov esp, ebp
        pop ebp
        ret 4
    }
}

static Word state_word(const unsigned char* state, unsigned offset) {
    Word value;
    std::memcpy(&value, state + offset, sizeof(value));
    return value;
}

static unsigned short state_half(const unsigned char* state, unsigned offset) {
    unsigned short value;
    std::memcpy(&value, state + offset, sizeof(value));
    return value;
}

static void state_words(Word* out, const unsigned char* state) {
    out[0] = state_half(state, 2); // SW
    out[1] = state[4];            // abridged physical FTW
    out[2] = state_word(state, 24);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) {
        std::fprintf(stderr, "usage: control-camera.exe <Control.dll path>\n");
        return 1;
    }
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    SetUnhandledExceptionFilter(fault);
    HMODULE module = load_gog_camera_image(argv[1], GogCameraImage::control);
    if (!module) {
        std::fprintf(stderr, "could not verify and load the GOG camera modules\n");
        return 2;
    }
    auto* image = reinterpret_cast<unsigned char*>(module);
    __asm { fxsave host_state }
    __asm { fninit }
    __asm { fldcw control_word }
    __asm { ldmxcsr mxcsr }
    __asm { mov eax, image }
    __asm { add eax, 240e0h }
    __asm { call eax }
    __asm { fxrstor host_state }

    auto* ngi = reinterpret_cast<unsigned char*>(GetModuleHandleW(L"NGI32.dll"));
    auto** fast = *reinterpret_cast<void***>(image + 0x3b0a8);
    if (!ngi || !fast || fast[0x3c / 4] != ngi + 0x17d70 ||
        fast[0x10 / 4] != ngi + 0x1c540 ||
        *reinterpret_cast<void**>(image + 0x3b0a4) != ngi + 0x1b6e0) {
        std::fprintf(stderr, "unexpected Control.dll camera dependencies\n");
        return 3;
    }
    selector_entry = image + 0x2376e;

    alignas(16) Word packet[43], basis[16], controller[0xdc / 4], vtable[8] = {};
    vtable[7] = reinterpret_cast<Word>(&publish);
    struct Camera { Word* table; } camera = {vtable};
    while (std::fread(packet, sizeof(packet), 1, stdin) == 1) {
        std::memset(controller, 0, sizeof(controller));
        controller[0x38 / 4] = reinterpret_cast<Word>(&camera);
        controller[0x50 / 4] = packet[0];
        std::memcpy(basis, packet + 1, sizeof(basis));
        controller[0x94 / 4] = packet[17];
        controller[0x98 / 4] = packet[18];
        const Inputs input = {controller, basis};
        published = 0;
        publication_selector = 0xffffffff;
        std::memset(result, 0, sizeof(result));

        __asm { fxsave host_state }
        __asm { fninit }
        __asm { fldcw control_word }
        __asm { ldmxcsr mxcsr }
        __asm { fxsave before_state }
        const Word preserved_ebx = aligned_selector(&input);
        __asm { fxsave after_state }
        __asm { fxrstor host_state }
        if (!preserved_ebx) {
            std::fprintf(stderr, "camera selector did not preserve EBX\n");
            return 6;
        }

        packet[19] = published;
        packet[20] = publication_selector;
        std::memcpy(packet + 21, result, sizeof(result));
        state_words(packet + 37, before_state);
        state_words(packet + 40, after_state);
        if (std::fwrite(packet, sizeof(packet), 1, stdout) != 1 || std::fflush(stdout) != 0) return 4;
    }
    return std::ferror(stdin) || std::ferror(stdout) ? 5 : 0;
}
