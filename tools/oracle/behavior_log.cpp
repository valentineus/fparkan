// Behavior.dll diagnostic stream. The CRT file formatter is intercepted so
// failure and reentrant changes can be tested without opening a file.
#include "gog_image.h"
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cwchar>
#include <cstring>
#include <intrin.h>
#include <vector>

using Word = std::uint32_t;
static constexpr Word base = 0x10000000, table_id = 0x9000, file_id = 0x8000;
static constexpr Word edi_value = 0xcafed00d, file_value = 0x11223344;
static BYTE* image;
static Word* logger;
static Word mode, formats;
static Word nodes[4][0x140 / 4], file_stream[0x140 / 4], table[7];
static std::vector<Word> events;

static LONG CALLBACK on_exception(EXCEPTION_POINTERS* e) {
    const auto* c = e->ContextRecord;
    std::fprintf(stderr, "exception %08lx rva=%08lx\n", e->ExceptionRecord->ExceptionCode,
                 c->Eip - reinterpret_cast<Word>(image));
    ExitProcess(9);
}

static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static void check(bool ok) { if (!ok) std::abort(); }
static Word normalized(Word p) {
    const Word global = ptr(logger);
    if (p >= global && p - global < 0x140) return base + 0x67010 + p - global;
    for (Word i = 0; i < 4; ++i) {
        const Word start = ptr(nodes[i]);
        if (p >= start && p - start < 0x140) return 0x4000 + i * 0x1000 + p - start;
    }
    const Word file = ptr(file_stream);
    if (p >= file && p - file < sizeof(file_stream)) return file_id + p - file;
    if (p == ptr(table)) return table_id;
    const Word start = ptr(image);
    if (p >= start && p - start < 0x70000) return base + p - start;
    return p;
}
static void event(Word kind, Word self, Word arg) {
    events.insert(events.end(), {kind, normalized(self), normalized(arg)});
}
static Word __fastcall open_stream(Word* self, Word) {
    event(0, ptr(self), 0);
    if (mode == 4) self[1] = ptr(nodes[3]);
    return ptr(file_stream);
}
static Word __fastcall close_stream(Word* self, Word, Word stream) {
    event(4, ptr(self), stream);
    if (mode == 5) self[1] = ptr(nodes[3]);
    return 0xfedcba98;
}
static Word __fastcall prepare(Word* self, Word) {
    event(0x14, ptr(self), 0);
    if (mode == 3) self[1] = ptr(nodes[3]);
    return 0xabc;
}
static Word __fastcall enabled(Word* self, Word) {
    event(0x18, ptr(self), 0);
    return self[0x120 / 4] && static_cast<std::int32_t>(self[0x128 / 4]) <=
        static_cast<std::int32_t>(self[0x124 / 4]);
}
static int __cdecl format_file(Word file, Word format, const char* text) {
    events.insert(events.end(), {0x100, normalized(file), normalized(format)});
    const Word address = ptr(text);
    if (address >= ptr(image) && address - ptr(image) < 0x70000) {
        events.insert(events.end(), {0, normalized(address)});
    } else {
        events.push_back(1);
        do { events.push_back(static_cast<unsigned char>(*text)); } while (*text++);
        events.push_back(0x100);
    }
    ++formats;
    if (mode == 6 && formats == 1) logger[8 / 4] = 1;
    return mode == 6 ? -1 : 0;
}
static int __cdecl format_local(char* destination, const char* format, Word value) {
    check(format == reinterpret_cast<const char*>(image + 0x63110));
    return sprintf_s(destination, 0x100, "0x%X", value);
}
static void patch(Word rva, const void* target, BYTE saved[5], bool install) {
    BYTE* p = image + rva;
    DWORD old, ignored;
    check(VirtualProtect(p, 5, PAGE_EXECUTE_READWRITE, &old) != 0);
    if (install) {
        std::memcpy(saved, p, 5);
        p[0] = 0xe9;
        const Word rel = ptr(target) - ptr(p + 5);
        std::memcpy(p + 1, &rel, 4);
    } else std::memcpy(p, saved, 5);
    check(VirtualProtect(p, 5, old, &ignored) != 0);
    check(FlushInstructionCache(GetCurrentProcess(), p, 5) != 0);
}
__declspec(naked) static Word __cdecl invoke_raw(void*, Word, Word, Word) {
    __asm {
        push ebp
        mov ebp, esp
        push edi
        mov edi, 0xcafed00d
        mov ecx, [ebp + 12]
        cmp dword ptr [ebp + 20], 3
        je stdcall_entry
        push dword ptr [ebp + 16]
        call dword ptr [ebp + 8]
        jmp done
    stdcall_entry:
        push dword ptr [ebp + 16]
        push 0x1234
        call dword ptr [ebp + 8]
    done:
        pop edi
        pop ebp
        ret
    }
}
static Word invoke(Word op, Word arg) {
    void* entry = image + (op == 0 ? 0x45320 : op == 1 ? 0x45100 : op == 2 ? 0x45590 : 0x8580);
    return invoke_raw(entry, ptr(logger), arg, op);
}
struct FpImage { Word control, status, tags, pointers[4]; BYTE st[8][10]; };
static_assert(sizeof(FpImage) == 108);
alignas(16) static BYTE host_fp[512];
static void run(Word op, Word test_mode, Word arg) {
    mode = test_mode;
    formats = 0;
    events.clear();
    std::memset(logger, 0, 0x140);
    std::memset(nodes, 0, sizeof(nodes));
    std::memset(file_stream, 0, sizeof(file_stream));
    for (Word i = 0; i < 5; ++i) {
        Word* node = i == 0 ? logger : nodes[i - 1];
        node[0] = ptr(table);
        node[1] = i < 4 ? ptr(nodes[i]) : 0;
        node[2] = 2;
        std::memcpy(reinterpret_cast<BYTE*>(node) + 0x1c, "stream", 7);
        node[0x120 / 4] = mode == 2 ? 0 : 1;
        node[0x124 / 4] = mode == 7 ? 0xffffffff : 3;
        node[0x12c / 4] = 0;
    }
    if (mode == 0) logger[1] = 0;
    file_stream[1] = file_value;
    FpImage before{}, after{};
    __asm {
        fxsave host_fp
        fninit
        fld1
        fldz
        fnsave before
        frstor before
    }
    const Word result = invoke(op, arg);
    __asm {
        fnsave after
        fxrstor host_fp
    }
    check(before.control == after.control && before.status == after.status && before.tags == after.tags &&
          std::memcmp(before.st, after.st, sizeof(before.st)) == 0);
    std::printf("C %u %u %08x %08x\n", op, mode, arg, normalized(result));
    for (Word v : events) std::printf("%08x ", v);
    std::puts("");
    for (Word i = 0; i < 6; ++i) {
        Word* node = i == 0 ? logger : i == 5 ? file_stream : nodes[i - 1];
        std::printf("M %u", i);
        for (Word j = 0; j < 0x140 / 4; ++j) std::printf(" %08x", normalized(node[j]));
        std::puts("");
    }
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && argc != 4) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xdd,0xfb,0xdb,0xde,0x07,0x83,0x23,0x58,0xfe,0x6e,0x35,0xe0,0x1c,0x8d,0xba,0x9b,
        0x58,0xe7,0x31,0x37,0x89,0x49,0x8b,0x60,0x49,0xed,0x51,0xd4,0xed,0x9b,0xaf,0x99};
    HMODULE module = map_gog_image(argv[1], 446464, sha);
    if (!module) return 3;
    image = reinterpret_cast<BYTE*>(module);
    AddVectoredExceptionHandler(1, on_exception);
    logger = reinterpret_cast<Word*>(image + 0x67010);
    table[0] = ptr(reinterpret_cast<void*>(open_stream));
    table[1] = ptr(reinterpret_cast<void*>(close_stream));
    table[5] = ptr(reinterpret_cast<void*>(prepare));
    table[6] = ptr(reinterpret_cast<void*>(enabled));
    BYTE saved[5], saved_format[5];
    patch(0x4d89e, reinterpret_cast<const void*>(format_file), saved, true);
    patch(0x4ccf3, reinterpret_cast<const void*>(format_local), saved_format, true);
    for (Word op = 0; op < 4; ++op) for (Word m = 0; m < 8; ++m) {
        if (argc == 4 && (op != std::wcstoul(argv[2], nullptr, 10) || m != std::wcstoul(argv[3], nullptr, 10))) continue;
        Word arg = op == 3 ? 0xffffffff : op == 1 ? ptr(image + 0x5dcdc) :
            op == 2 ? 0 : (m == 0 ? 0 : m == 1 ? 1 : m == 2 ? 0xffffffff :
                          m == 3 ? 0x80000000 : 0x12345678);
        run(op, m, arg);
    }
    patch(0x4d89e, reinterpret_cast<const void*>(format_file), saved, false);
    patch(0x4ccf3, reinterpret_cast<const void*>(format_local), saved_format, false);
    FreeLibrary(module);
    return 0;
}
