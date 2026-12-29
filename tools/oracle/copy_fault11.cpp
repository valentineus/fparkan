// Ngi32 +12010. Capture the first native access violation on a null destination.
#include "gog_image.h"
#include <cstdio>
#include <cstring>
#include <cwchar>

using Word = unsigned long;
static BYTE* image;
static Word fault_ip, fault_kind, fault_address, fault_code;
static Word ptr(const void* p) { return reinterpret_cast<Word>(p); }
static Word word(const BYTE* p) {
    Word v;
    std::memcpy(&v, p, sizeof(v));
    return v;
}
static int capture(EXCEPTION_POINTERS* e) {
    const auto* r = e->ExceptionRecord;
    if (r->ExceptionCode != EXCEPTION_ACCESS_VIOLATION ||
        r->NumberParameters < 2) return EXCEPTION_CONTINUE_SEARCH;
    fault_code = r->ExceptionCode;
    fault_ip = e->ContextRecord->Eip - ptr(image);
    fault_kind = static_cast<Word>(r->ExceptionInformation[0]);
    fault_address = static_cast<Word>(r->ExceptionInformation[1]);
    return EXCEPTION_EXECUTE_HANDLER;
}
// No objects with C++ destructors in the SEH frame.
static bool invoke(Word* lib, Word entry, Word index) {
    __try {
        __asm {
            push 0
            push index
            push lib
            call entry
        }
        return true;
    } __except(capture(GetExceptionInformation())) {
        return false;
    }
}
int wmain(int argc, wchar_t** argv) {
    if (argc != 3) return 1;
    const std::array<BYTE, 32> sha = {
        0xba,0xb9,0x84,0x0d,0x94,0xf4,0xe4,0xe7,0x4f,0xfc,0x26,0x67,0x77,0x24,0xfa,0x89,
        0x6c,0xf4,0x82,0x38,0x45,0x50,0x4d,0x09,0xa9,0xe0,0x25,0xf8,0x00,0x16,0xed,0xf5};
    image = reinterpret_cast<BYTE*>(map_gog_image(argv[1], 253952, sha));
    if (!image) return 2;
    FILE* f = nullptr;
    if (_wfopen_s(&f, argv[2], L"rb") || !f) return 3;
    if (std::fseek(f, 0, SEEK_END)) return 4;
    const long length = std::ftell(f);
    if (length < 80 || length > 1024 * 1024 || std::fseek(f, 0, SEEK_SET)) return 4;
    std::vector<BYTE> resource(static_cast<size_t>(length));
    if (std::fread(resource.data(), 1, resource.size(), f) != resource.size()) return 5;
    std::fclose(f);
    const Word count = word(resource.data() + 8);
    if (word(resource.data()) != 0x7365524e || word(resource.data()+12) != resource.size() ||
        count != 1 || resource.size() < 16 + count * 64) return 6;
    const Word directory = static_cast<Word>(resource.size()) - count * 64;
    const Word size = word(resource.data() + directory + 12);
    const Word offset = word(resource.data() + directory + 56);
    if (size < 8 || offset < 16 || offset > directory || size > directory - offset) return 6;
    Word lib[] = {ptr(image + 0x318bc), count, ptr(resource.data()), ptr(resource.data() + directory)};
    const Word entry = *reinterpret_cast<Word*>(lib[0] + 0x1c);
    if (entry != ptr(image + 0x12010)) return 7;
    for (Word mode = 0; mode < 4; ++mode) {
        *reinterpret_cast<Word*>(image + 0x3a1b8) = ptr(image + ((mode & 1) ? 0x1e5d0 : 0x26070));
        *reinterpret_cast<Word*>(image + 0x3a19c) = ptr(image + ((mode & 2) ? 0x24bb0 : 0x20120));
        fault_code = fault_ip = fault_kind = fault_address = 0;
        const bool returned = invoke(lib, entry, 0);
        std::printf("mode=%lu returned=%u code=%08lx rva=%08lx access=%lu address=%08lx\n",
                    mode, returned ? 1u : 0u, fault_code, fault_ip, fault_kind, fault_address);
        if (returned || fault_code != EXCEPTION_ACCESS_VIOLATION || fault_kind != 1 || fault_address ||
            fault_ip != ((mode & 1) ? 0x1e60ful : 0x260a4ul)) return 8;
    }
    FreeLibrary(reinterpret_cast<HMODULE>(image));
    return 0;
}
