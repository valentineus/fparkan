// Behavior.dll constructor chain and its independent embedded constructor.
#include "behavior_constructor_oracle.h"
#include <cwchar>

static constexpr Word object_words = 0xc3c / 4;
alignas(16) static Word object[object_words];
static BYTE* owner_target;
static BYTE* reset_target;
static Word boundary[4];
static Word saved_receiver;
static Word clock_second;
static Word entry[2];
struct FpImage {
    Word control, status, tags, pointers[4];
    BYTE st[8][10];
};
static_assert(sizeof(FpImage) == 108);
static FpImage captured;

// Save the x87 state without changing the native call's stack or registers.
// The nested constructor and its cleanup use integer instructions.
__declspec(naked) static void call_owner() {
    __asm {
        push edx
        mov edx, [esp + 8]
        mov dword ptr [entry], edx
        mov edx, [esp + 34h]
        mov dword ptr [entry + 4], edx
        pop edx
        fnsave captured
        frstor captured
        jmp dword ptr [owner_target]
    }
}

// The caller has already pushed the argument and set the SEH state.
// Restore the original constructor frame before returning to our caller.
#pragma warning(push)
#pragma warning(disable: 4733)
__declspec(naked) static void stop_at_next_call() {
    __asm {
        mov dword ptr [boundary], ecx
        mov edx, [esp]
        mov dword ptr [boundary + 4], edx
        mov dword ptr [boundary + 8], eax
        mov edx, dword ptr [esp + 2ch]
        mov dword ptr [boundary + 12], edx
        mov edx, dword ptr [esp + 34h]
        mov dword ptr [saved_receiver], edx
        add esp, 4
        mov ecx, [esp + 20h]
        mov dword ptr fs:[0], ecx
        mov eax, esi
        pop edi
        pop esi
        pop ebp
        pop ebx
        add esp, 1ch
        ret 4
    }
}
#pragma warning(pop)

// +0x376a follows RET 8 from +0xdf60, so ESP is four bytes higher.
// Capture the x87 state and both former arguments before restoring the frame.
#pragma warning(push)
#pragma warning(disable: 4733)
__declspec(naked) static void stop_after_clock() {
    __asm {
        mov dword ptr [boundary], ecx
        mov edx, dword ptr [esp - 8]
        mov dword ptr [boundary + 4], edx
        mov dword ptr [boundary + 8], eax
        mov edx, dword ptr [esp + 28h]
        mov dword ptr [boundary + 12], edx
        mov edx, dword ptr [esp + 30h]
        mov dword ptr [saved_receiver], edx
        mov edx, dword ptr [esp - 4]
        mov dword ptr [clock_second], edx
        fnsave captured
        frstor captured
        mov ecx, [esp + 20h]
        mov dword ptr fs:[0], ecx
        mov eax, esi
        pop edi
        pop esi
        pop ebp
        pop ebx
        add esp, 1ch
        ret 4
    }
}
#pragma warning(pop)

__declspec(noinline) static Word invoke(Word owner) {
    Word result = 0xffffffff;
    __try {
        using Constructor = void* (__thiscall*)(void*, Word);
        void* value = reinterpret_cast<Constructor>(image + 0x3600)(object, owner);
        check(value == object);
        result = 0x5000;
    } __except (capture(GetExceptionInformation())) {
    }
    return result;
}

__declspec(noinline) static void run_reset(Word eax_input, Word seed) {
    Word words[] = {seed, ~seed, seed ^ 0x9e3779b9u};
    Word result;
    Word* receiver = words + 1;
    __asm {
        mov ecx, receiver
        mov eax, eax_input
        call dword ptr [reset_target]
        mov result, eax
    }
    check(words[1] == ptr(image + 0x5943c));
    words[1] = 0x1005943c;
    check(std::fwrite(&result, 4, 1, stdout) == 1);
    check(std::fwrite(words, 4, 3, stdout) == 3);
}

static void normalize_embedded(Word* words, Word base) {
    for (Word offset : {0u, 0x2cu, 0x94u, 0xa8u, 0xbcu, 0xd0u}) {
        Word& value = words[(base + offset) / 4];
        for (Word rva : {0x5987cu, 0x59888u, 0x59884u, 0x59880u}) {
            if (value == ptr(image + rva)) value = 0x10000000 + rva;
        }
    }
}

__declspec(noinline) static void run_embedded(const Word* q) {
    constexpr Word words = 0x140 / 4;
    for (Word i = 0; i < words; ++i) object[i] = q[0] ^ (i * 0x9e3779b9u);
    std::memcpy(image + 0x66c48, q + 2, 20);
    using Constructor = void* (__thiscall*)(void*, Word);
    check(reinterpret_cast<Constructor>(image + 0x1f290)(object, q[1]) == object);
    auto output = std::array<Word, words>{};
    std::memcpy(output.data(), object, sizeof(output));
    normalize_embedded(output.data(), 0);
    const Word result = 0x5000;
    check(std::fwrite(&result, 4, 1, stdout) == 1);
    check(std::fwrite(output.data(), 4, words, stdout) == words);
}

static void run(const Word* q, Word mode) {
    const bool extended = mode >= 1;
    const bool region = mode >= 2;
    const bool clock = mode == 3;
    fail_at = q[0];
    check(fail_at <= 4);
    event_count = allocations = 0;
    std::memset(events, 0, sizeof(events));
    std::memset(exception_record, 0, sizeof(exception_record));
    std::memset(exception_object, 0, sizeof(exception_object));
    std::memset(boundary, 0, sizeof(boundary));
    saved_receiver = 0;
    clock_second = 0;
    std::memset(entry, 0, sizeof(entry));
    for (Word i = 0; i < object_words; ++i) object[i] = q[1] ^ (i * 0x9e3779b9u);
    for (Word i = 0; i < 4; ++i) {
        for (Word j = 0; j < sizeof(blocks[i]); ++j) {
            blocks[i][j] = static_cast<BYTE>(q[1] + i * 31 + j * 17);
        }
    }
    std::memcpy(image + 0x66b88, q + 3, 20);
    std::memcpy(image + 0x5d0e0, q + 8, 8);
    std::memcpy(image + 0x66f2c, q + 10, 20);
    if (extended) std::memcpy(image + 0x66c48, q + 15, 20);
    if (region) std::memcpy(image + 0x66cb4, q + 20, 20);
    alignas(16) BYTE host_fp[512];
    const WORD control = 0x007f;
    __asm {
        fxsave host_fp
        fninit
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fldz
        fninit
        fldcw word ptr [control]
        fld1
        fldz
    }
    const Word result = invoke(q[2]);
    __asm { fxrstor host_fp }
    if (result == 0x5000) {
        check(boundary[0] == ptr(object) + (clock ? 0x404 : region ? 0x3d4 : extended ? 0x35c : 0x220));
        check(boundary[1] == (clock ? 0x3dcccccdu : region ? ptr(image + 0x66b88) : 0u));
        check(boundary[2] == ptr(object) + (clock ? 0x3f8 : region ? 0x35c : extended ? 0x220 : 0xb8));
        check(boundary[3] == (region ? 3u : extended ? 2u : 1u));
        if (region) {
            check(saved_receiver == ptr(object) + 0x3d0);
            saved_receiver = 0x3d0;
            if (!clock) boundary[1] = 0x10066b88;
            if (clock) check(clock_second == 0x3dcccccd);
        }
        boundary[0] -= ptr(object);
        boundary[2] -= ptr(object);
    }
    auto output = std::array<Word, object_words>{};
    std::memcpy(output.data(), object, sizeof(object));
    for (Word off : {0u, 4u, 8u, 0xcu, 0x7cu, 0xb8u, 0x1a0u, 0x1b4u,
                     0x1c8u, 0x1e0u, 0x1e4u, 0x1e8u, 0x1fcu}) {
        const Word value = output[off / 4];
        for (Word rva : {0x59488u, 0x5945cu, 0x59448u, 0x59440u, 0x5943cu,
                         0x59568u, 0x59538u, 0x59550u, 0x59f94u, 0x59698u,
                         0x598a0u, 0x5968cu, 0x59674u, 0x59618u}) {
            if (value == ptr(image + rva)) output[off / 4] = 0x10000000 + rva;
        }
    }
    for (Word off : {0x1f4u, 0x208u}) {
        const Word value = output[off / 4];
        for (Word i = 0; i < 4; ++i) {
            if (value == ptr(blocks[i])) output[off / 4] = 0x7000 + i * 0x1000;
        }
    }
    if (extended) normalize_embedded(output.data(), 0x220);
    if (region && output[0x35c / 4] == ptr(image + 0x5956c)) {
        output[0x35c / 4] = 0x1005956c;
    }
    check(std::fwrite(&result, 4, 1, stdout) == 1);
    check(std::fwrite(boundary, 4, 4, stdout) == 4);
    check(std::fwrite(entry, 4, 2, stdout) == 2);
    check(std::fwrite(output.data(), 4, output.size(), stdout) == output.size());
    check(std::fwrite(image + 0x5d0e0, 1, 8, stdout) == 8);
    check(std::fwrite(&event_count, 4, 1, stdout) == 1);
    check(std::fwrite(events, 1, sizeof(events), stdout) == sizeof(events));
    check(std::fwrite(blocks, 1, sizeof(blocks), stdout) == sizeof(blocks));
    check(std::fwrite(exception_record, 1, sizeof(exception_record), stdout) == sizeof(exception_record));
    check(std::fwrite(exception_object, 1, sizeof(exception_object), stdout) == sizeof(exception_object));
    const Word fp[] = {captured.status & 0xffff, captured.tags & 0xffff};
    check((captured.control & 0xffff) == control);
    check(std::fwrite(fp, 4, 2, stdout) == 2);
    check(std::fwrite(captured.st, 1, sizeof(captured.st), stdout) == sizeof(captured.st));
    if (region) {
        check(std::fwrite(&saved_receiver, 4, 1, stdout) == 1);
    }
    if (clock) check(std::fwrite(&clock_second, 4, 1, stdout) == 1);
}

int wmain(int argc, wchar_t** argv) {
    const bool reset = argc == 3 && std::wcscmp(argv[2], L"--reset") == 0;
    const bool embedded = argc == 3 && std::wcscmp(argv[2], L"--embedded") == 0;
    const bool extended = argc == 3 && std::wcscmp(argv[2], L"--extended") == 0;
    const bool region = argc == 3 && std::wcscmp(argv[2], L"--region") == 0;
    const bool clock = argc == 3 && std::wcscmp(argv[2], L"--clock") == 0;
    if (argc != 2 && !reset && !embedded && !extended && !region && !clock) return 2;
    HMODULE module = initialize_behavior_constructor(argv[1]);
    if (!module) return 3;
    if (reset) {
        reset_target = image + 0xeb50;
        Word request[2];
        while (std::fread(request, 4, 2, stdin) == 2) run_reset(request[0], request[1]);
        check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
        return FreeLibrary(module) ? 0 : 4;
    }
    if (embedded) {
        Word request[7];
        while (std::fread(request, 4, 7, stdin) == 7) run_embedded(request);
        check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
        return FreeLibrary(module) ? 0 : 4;
    }
    owner_target = image + 0x36290;
    patch(0x3701, reinterpret_cast<const void*>(call_owner), 0xe8);
    if (clock) patch(0x376a, reinterpret_cast<const void*>(stop_after_clock));
    else patch(region ? 0x3741 : extended ? 0x3723 : 0x3712,
               reinterpret_cast<const void*>(stop_at_next_call));
    Word request[25];
    const Word mode = clock ? 3u : region ? 2u : extended ? 1u : 0u;
    const Word length = (region || clock) ? 25u : extended ? 20u : 15u;
    while (std::fread(request, 4, length, stdin) == length) run(request, mode);
    check(std::feof(stdin) != 0 && std::ferror(stdin) == 0);
    return FreeLibrary(module) ? 0 : 4;
}
