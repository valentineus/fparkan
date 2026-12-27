#pragma once

// Shared oracle for Behavior.dll +0x20660 and +0x36290. Allocation and
// release are recorded, and the exception tail byte is initialized before
// +0x45780. Native constructors and C++ unwind handlers execute.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
static BYTE* image;
static BYTE* exception_init;
alignas(16) static BYTE blocks[4][2304];
static Word events[12][3], event_count, allocations, fail_at;
static Word exception_record[6];
static BYTE exception_object[264];
static void check(bool value) { if (!value) std::abort(); }
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word load(const BYTE* p) { Word value; std::memcpy(&value, p, 4); return value; }
static void store(BYTE* p, Word value) { std::memcpy(p, &value, 4); }

static void event(Word kind, Word value, Word site) {
    check(event_count < 12);
    events[event_count][0] = kind;
    events[event_count][1] = value;
    events[event_count++][2] = site;
}

#pragma intrinsic(_ReturnAddress)
__declspec(noinline) static void* __cdecl allocate(Word bytes) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    check(allocations < 4 && bytes <= sizeof(blocks[0]));
    event(1, bytes, site);
    const Word index = allocations++;
    return fail_at == index + 1 ? nullptr : blocks[index];
}

__declspec(noinline) static void __cdecl release(void* address) {
    const Word site = ptr(_ReturnAddress()) - ptr(image) - 5;
    for (Word i = 0; i < 4; ++i) {
        if (address == blocks[i]) { event(2, 0x7000 + i * 0x1000, site); return; }
    }
    std::abort();
}

static int capture(EXCEPTION_POINTERS* info) {
    const EXCEPTION_RECORD* r = info->ExceptionRecord;
    if (r->ExceptionCode != 0xe06d7363) return EXCEPTION_CONTINUE_SEARCH;
    check(r->NumberParameters == 3 && r->ExceptionInformation[0] == 0x19930520);
    check(r->ExceptionInformation[2] == ptr(image + 0x5a878));
    std::memcpy(exception_object, reinterpret_cast<void*>(r->ExceptionInformation[1]), 264);
    check(load(exception_object) == ptr(image + 0x5a068));
    store(exception_object, 0x10000000 + 0x5a068);
    exception_record[0] = r->ExceptionCode;
    exception_record[1] = r->ExceptionFlags;
    exception_record[2] = r->NumberParameters;
    exception_record[3] = static_cast<Word>(r->ExceptionInformation[0]);
    exception_record[4] = 0x200000;
    exception_record[5] = 0x10000000 + 0x5a878;
    return EXCEPTION_EXECUTE_HANDLER;
}

static void patch(Word rva, const void* target, BYTE opcode = 0xe9) {
    BYTE* p = image + rva;
    DWORD old, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    p[0] = opcode;
    store(p + 1, ptr(target) - ptr(p + 5));
    check(VirtualProtect(p, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
}

// Supply a known value for the byte the native +45780 leaves untouched.
__declspec(naked) static void seed_exception_tail() {
    __asm {
        mov byte ptr [ecx + 107h], 0a5h
        jmp dword ptr [exception_init]
    }
}

// The image is mapped without DllMain. Resolve its Windows imports for SEH
// and RaiseException while keeping all game DLLs unmapped.
static void resolve_kernel_imports() {
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(image);
    const auto* nt = reinterpret_cast<const IMAGE_NT_HEADERS32*>(image + dos->e_lfanew);
    const auto dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    const auto* desc = reinterpret_cast<const IMAGE_IMPORT_DESCRIPTOR*>(image + dir.VirtualAddress);
    for (; desc->Name; ++desc) {
        if (_stricmp(reinterpret_cast<const char*>(image + desc->Name), "KERNEL32.dll") != 0) continue;
        const auto* names = reinterpret_cast<const IMAGE_THUNK_DATA32*>(image + desc->OriginalFirstThunk);
        auto* iat = reinterpret_cast<IMAGE_THUNK_DATA32*>(image + desc->FirstThunk);
        HMODULE kernel = GetModuleHandleW(L"kernel32.dll");
        check(kernel != nullptr);
        for (; names->u1.AddressOfData; ++names, ++iat) {
            const DWORD entry = names->u1.AddressOfData;
            const char* name = IMAGE_SNAP_BY_ORDINAL32(entry)
                ? MAKEINTRESOURCEA(IMAGE_ORDINAL32(entry))
                : reinterpret_cast<const IMAGE_IMPORT_BY_NAME*>(image + entry)->Name;
            FARPROC address = GetProcAddress(kernel, name);
            check(address != nullptr);
            DWORD old, ignored;
            check(VirtualProtect(iat, sizeof(*iat), PAGE_READWRITE, &old) != 0);
            iat->u1.Function = ptr(address);
            check(VirtualProtect(iat, sizeof(*iat), old, &ignored) != 0);
        }
        return;
    }
    std::abort();
}

static HMODULE initialize_behavior_constructor(const wchar_t* path) {
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    constexpr std::array<BYTE, 32> sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99};
    HMODULE module = map_gog_image(path, 446464, sha);
    if (!module) return nullptr;
    image = reinterpret_cast<BYTE*>(module);
    exception_init = image + 0x45780;
    resolve_kernel_imports();
    patch(0x4c6da, reinterpret_cast<const void*>(allocate));
    patch(0x4c69e, reinterpret_cast<const void*>(release));
    for (Word site : {0x1188fu, 0x118f7u, 0x1022du, 0x10267u}) {
        patch(site, reinterpret_cast<const void*>(seed_exception_tail), 0xe8);
    }
    check(_setmode(_fileno(stdin), _O_BINARY) != -1);
    check(_setmode(_fileno(stdout), _O_BINARY) != -1);
    return module;
}
