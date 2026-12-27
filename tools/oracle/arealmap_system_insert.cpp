// ArealMap +2ced0 / +2cfe0. Control the virtual methods and nested insertions.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <intrin.h>
#include <io.h>

using Word = std::uint32_t;
using Object = std::array<Word, 0x134 / 4>;
using Entry = Word (__thiscall*)(Word*, Word);
using Gate = Word (__thiscall*)(Word*);
static_assert(sizeof(void*) == 4);
struct Storage { Word prefix; Object object; };
static Storage storage;
static Object& source = storage.object;
static Object first, second;
static std::array<Word, 7> table_a, table_b;
static Word image, mode, handle, count;
static std::array<std::array<Word, 8>, 5> events;

static void check(bool condition, int line) {
    if (!condition) {
        std::fprintf(stderr, "check failed at %d, mode %u\n", line, mode);
        std::abort();
    }
}
#define check(x) check((x), __LINE__)
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word norm(Word p) {
    if (!p) return 0;
    if (p == ptr(source.data())) return 0x4000;
    if (p == ptr(source.data()) - 4) return 0x3ffc;
    if (p == ptr(first.data())) return 0x5000;
    if (p == ptr(first.data()) + 1) return 0x5001;
    if (p == ptr(first.data()) + 3) return 0x5003;
    if (p == ptr(second.data())) return 0x6000;
    if (p == ptr(table_a.data())) return 0x7000;
    if (p == ptr(table_b.data())) return 0x7400;
    if (p == ptr(&handle)) return 0x8000;
    if (p >= image && p - image < 0x50000) return 0x10000000 + p - image;
    return p;
}
static void event(Word kind, Word site, Word receiver, Word method, Word arg) {
    check(count < events.size());
    events[count++] = {kind, site, receiver, method, arg, norm(source[1]),
        source[2], source[0x128 / 4]};
}
static __declspec(noinline) Word __fastcall gate_a(Word* self, void*) {
    check(self == source.data());
    const Word ret = ptr(_ReturnAddress()) - image;
    event(1, ret - 3, 0x4000, 0x7118, 0);
    const Word result = reinterpret_cast<Gate>(image + 0x2cea0)(self);
    if (mode == 1) { source[0] = ptr(table_b.data()); source[1] = ptr(second.data()); }
    return result;
}
static __declspec(noinline) Word __fastcall gate_b(Word* self, void*) {
    check(self == source.data());
    const Word ret = ptr(_ReturnAddress()) - image;
    event(1, ret - 3, 0x4000, 0x7518, 0);
    return reinterpret_cast<Gate>(image + 0x2d430)(self);
}
static __declspec(noinline) void __fastcall prepare_a(Word* self, void*) {
    check(self == source.data());
    event(2, ptr(_ReturnAddress()) - image - 3, 0x4000, 0x7114, 0);
    if (mode == 2) { source[0] = ptr(table_b.data()); source[1] = ptr(second.data()); }
}
static __declspec(noinline) void __fastcall prepare_b(Word* self, void*) {
    check(self == source.data());
    event(2, ptr(_ReturnAddress()) - image - 3, 0x4000, 0x7514, 0);
}
static Word open_impl(Word* self, Word ret, Word method) {
    check(self == source.data());
    event(3, ret - 2, 0x4000, method, 0);
    if (mode == 3) { source[0] = ptr(table_b.data()); source[1] = 0; }
    return mode == 6 ? 0 : ptr(&handle);
}
static __declspec(noinline) Word __fastcall open_a(Word* self, void*) {
    return open_impl(self, ptr(_ReturnAddress()) - image, 0x7100);
}
static __declspec(noinline) Word __fastcall open_b(Word* self, void*) {
    return open_impl(self, ptr(_ReturnAddress()) - image, 0x7500);
}
static Word close_impl(Word* self, Word arg, Word ret, Word method) {
    check(self == source.data());
    event(5, ret - 3, 0x4000, method, norm(arg));
    if (mode == 5) source[1] = ptr(second.data());
    return 0xdeadbeef;
}
static __declspec(noinline) Word __fastcall close_a(Word* self, void*, Word arg) {
    return close_impl(self, arg, ptr(_ReturnAddress()) - image, 0x7104);
}
static __declspec(noinline) Word __fastcall close_b(Word* self, void*, Word arg) {
    return close_impl(self, arg, ptr(_ReturnAddress()) - image, 0x7504);
}
static bool numeric;
static __declspec(noinline) Word __fastcall write_hook(Word stream, void*, Word value) {
    const Word ret = ptr(_ReturnAddress()) - image;
    event(4, ret - 5, norm(stream), 0,
        numeric ? *reinterpret_cast<const Word*>(value) : norm(value));
    if (mode == 4) {
        source[0] = ptr(table_b.data());
        source[1] = ptr(second.data());
        source[0x12c / 4] = 0x80000000;
    }
    return stream;
}
static Word next(Word& seed) { return seed = seed * 1664525u + 1013904223u; }
static void patch(Word rva, const BYTE* bytes, BYTE* old) {
    BYTE* at = reinterpret_cast<BYTE*>(image + rva);
    DWORD protection, ignored;
    check(VirtualProtect(at, 5, PAGE_EXECUTE_READWRITE, &protection) != 0);
    if (old) std::memcpy(old, at, 5);
    std::memcpy(at, bytes, 5);
    check(FlushInstructionCache(GetCurrentProcess(), at, 5) != 0);
    check(VirtualProtect(at, 5, protection, &ignored) != 0);
}
static void hook(Word rva, BYTE (&old)[5]) {
    BYTE jump[5] = {0xe9, 0, 0, 0, 0};
    const Word rel = ptr(reinterpret_cast<const void*>(write_hook)) - (image + rva + 5);
    std::memcpy(jump + 1, &rel, 4);
    patch(rva, jump, old);
}
static void run(const std::array<Word, 9>& request) {
    numeric = request[0] != 0; mode = request[1];
    check(request[0] <= 1 && mode <= 8 && request[2] <= 5);
    Word seed = request[8];
    for (Object* object : {&source, &first, &second})
        for (Word& value : *object) value = next(seed);
    source[0] = ptr(mode == 8 ? table_b.data() : table_a.data());
    const Word targets[] = {0, ptr(first.data()), ptr(source.data()), ptr(first.data()) + 1,
        ptr(first.data()) + 3, ptr(source.data()) - 4};
    source[1] = targets[request[2]];
    source[2] = request[3];
    source[0x120 / 4] = request[4]; source[0x124 / 4] = request[5];
    source[0x128 / 4] = request[6]; source[0x12c / 4] = request[7];
    BYTE* text = reinterpret_cast<BYTE*>(source.data()) + 0x1c;
    const Word length = (request[8] >> 8) % 24;
    for (Word i = 0; i < length; ++i) text[i] = static_cast<BYTE>('a' + (request[8] + i) % 26);
    text[length] = 0;
    count = 0; events = {};
    const Word argument = numeric ? request[7] : image + 0x3ea9c;
    const Word result = reinterpret_cast<Entry>(image + (numeric ? 0x2cfe0 : 0x2ced0))(source.data(), argument);
    const Word normalized = norm(result);
    check(std::fwrite(&normalized, 4, 1, stdout) == 1);
    for (Word i = 0; i < source.size(); ++i) {
        const Word value = i < 2 ? norm(source[i]) : source[i];
        check(std::fwrite(&value, 4, 1, stdout) == 1);
    }
    for (const Object* object : {&first, &second})
        check(std::fwrite(object->data(), 4, object->size(), stdout) == object->size());
    check(std::fwrite(&count, 4, 1, stdout) == 1);
    for (const auto& entry : events)
        check(std::fwrite(entry.data(), 4, entry.size(), stdout) == entry.size());
}
// Direct +0x2da30 probes use a controlled formatter and observe its writes
// before the caller tests the stream's exception flag.
static Word number_value, number_result, number_flag, number_calls, number_caught;
static __declspec(noinline) int __cdecl number_formatter(Word file, Word format, Word value) {
    check(file == 0x5000 && format == image + 0x3ff20 && value == number_value);
    ++number_calls;
    source[2] = number_flag;
    return static_cast<int>(number_result);
}
static int capture_number(EXCEPTION_POINTERS* pointers) {
    const auto* record = pointers->ExceptionRecord;
    if (record->ExceptionCode != 0xe06d7363)
        std::fprintf(stderr, "unexpected exception %08lx at %p image %08x access %08lx/%08lx eax %08lx ecx %08lx edx %08lx\n",
            record->ExceptionCode, record->ExceptionAddress, image, record->ExceptionInformation[0],
            record->ExceptionInformation[1], pointers->ContextRecord->Eax, pointers->ContextRecord->Ecx,
            pointers->ContextRecord->Edx);
    check(record->ExceptionCode == 0xe06d7363 && record->ExceptionFlags == 1 && record->NumberParameters == 3);
    const auto* args = record->ExceptionInformation;
    check(args[0] == 0x19930520 && args[2] == image + 0x3a53c);
    const auto* object = reinterpret_cast<const BYTE*>(args[1]);
    check(*reinterpret_cast<const Word*>(object) == image + 0x39be0);
    check(*reinterpret_cast<const Word*>(object + 4) == 7);
    const auto* message = reinterpret_cast<const BYTE*>(image + 0x3ff30);
    size_t i = 0;
    for (; i < 255 && message[i]; ++i) check(object[8 + i] == message[i]);
    for (; i < 255; ++i) check(object[8 + i] == 0);
    number_caught = 1;
    return EXCEPTION_EXECUTE_HANDLER;
}
static Word invoke_number(Word value) {
    Word result = 0;
    __try { result = reinterpret_cast<Entry>(image + 0x2da30)(source.data(), ptr(&value)); }
    __except (capture_number(GetExceptionInformation())) { }
    return result;
}
static void run_number(const std::array<Word, 5>& request) {
    Word seed = request[0];
    for (Word& value : source) value = next(seed);
    source[1] = 0x5000; source[2] = request[2];
    number_result = request[1]; number_flag = request[3]; number_value = request[4];
    number_calls = number_caught = 0;
    const Word result = invoke_number(number_value);
    check(number_calls == 1);
    check(number_caught == static_cast<Word>(static_cast<int>(number_result) < 0 && number_flag != 0));
    if (!number_caught) check(result == ptr(source.data()));
    const Word header[] = {number_caught, number_caught ? 0u : 0x4000u, number_calls};
    check(std::fwrite(header, 4, 3, stdout) == 3);
    check(std::fwrite(source.data(), 4, source.size(), stdout) == source.size());
}
static void number_loop() {
    BYTE old[5], jump[5] = {0xe9, 0, 0, 0, 0};
    const Word displacement = ptr(reinterpret_cast<const void*>(number_formatter)) - (image + 0x2ec3f + 5);
    std::memcpy(jump + 1, &displacement, 4);
    patch(0x2ec3f, jump, old);
    std::array<Word, 5> request;
    while (true) {
        const size_t count_read = std::fread(request.data(), 4, request.size(), stdin);
        if (!count_read && std::feof(stdin)) break;
        check(count_read == request.size()); run_number(request);
    }
    patch(0x2ec3f, old, nullptr);
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2 && (argc != 3 || std::wcscmp(argv[2], L"number") != 0)) return 2;
    constexpr std::array<BYTE, 32> sha = {
        0xa2,0x5f,0x92,0x54,0xeb,0xb3,0x39,0xd7,0x0e,0x2e,0x07,0xc8,0x12,0x19,0x50,0x19,
        0x1e,0x95,0x84,0xca,0x08,0x58,0xd8,0xe9,0xc2,0xe2,0xb6,0xc6,0x71,0xed,0xf6,0xea
    };
    std::vector<wchar_t> path;
    const HANDLE file = open_gog_image(argv[1], 294912, sha, path);
    if (!file) return 3;
    const HMODULE module = LoadLibraryExW(path.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    CloseHandle(file);
    if (!module) return 4;
    image = ptr(module);
    table_a = {ptr(reinterpret_cast<const void*>(open_a)), ptr(reinterpret_cast<const void*>(close_a)),
        0, 0, 0, ptr(reinterpret_cast<const void*>(prepare_a)), ptr(reinterpret_cast<const void*>(gate_a))};
    table_b = {ptr(reinterpret_cast<const void*>(open_b)), ptr(reinterpret_cast<const void*>(close_b)),
        0, 0, 0, ptr(reinterpret_cast<const void*>(prepare_b)), ptr(reinterpret_cast<const void*>(gate_b))};
    check(_setmode(_fileno(stdin), _O_BINARY) != -1 && _setmode(_fileno(stdout), _O_BINARY) != -1);
    if (argc == 3) {
        number_loop();
        check(std::fflush(stdout) == 0);
        return FreeLibrary(module) ? 0 : 5;
    }
    BYTE old_text[5], old_number[5];
    hook(0x2db60, old_text); hook(0x2da30, old_number);
    std::array<Word, 9> request;
    while (true) {
        const size_t read = std::fread(request.data(), 4, request.size(), stdin);
        if (!read && std::feof(stdin)) break;
        check(read == request.size()); run(request);
    }
    patch(0x2da30, old_number, nullptr); patch(0x2db60, old_text, nullptr);
    check(std::fflush(stdout) == 0);
    return FreeLibrary(module) ? 0 : 5;
}
