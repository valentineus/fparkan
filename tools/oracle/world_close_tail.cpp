// World3D.dll stdCloseGame prefix and input tail. The original instructions
// run in a private, unresolved image. Interpose OS, formatter, COM and free
// boundaries so the probe never changes the desktop or touches live input.
#include <windows.h>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <cstdarg>
#include <vector>

using Word = std::uint32_t;
static_assert(sizeof(void*) == 4);
static unsigned char* image;
static Word tail_entry_address;
static bool replace_device;
struct Event { Word kind, value; };
static std::vector<Event> events;
static Word device_a[1], device_b[1], factory[1], table[9];

static Word address(const void* p) { return reinterpret_cast<Word>(p); }
static Word& word(Word offset) { return *reinterpret_cast<Word*>(image + offset); }
static void check(bool ok, const char* message) {
    if (!ok) { std::fprintf(stderr, "failed %s\n", message); std::exit(2); }
}
static void patch(Word offset, const void* bytes, DWORD length) {
    DWORD old, ignored;
    check(VirtualProtect(image + offset, length, PAGE_EXECUTE_READWRITE, &old) != 0, "protect");
    std::memcpy(image + offset, bytes, length);
    check(VirtualProtect(image + offset, length, old, &ignored) != 0, "restore");
    check(FlushInstructionCache(GetCurrentProcess(), image + offset, length) != 0, "flush");
}
static void branch(Word offset, unsigned char op, const void* target) {
    unsigned char bytes[5] = {op};
    Word relative = address(target) - address(image + offset + 5);
    std::memcpy(bytes + 1, &relative, 4);
    patch(offset, bytes, 5);
}
static BOOL WINAPI clip(const RECT* rect) {
    check(rect == nullptr, "ClipCursor argument");
    events.push_back({1, 0});
    return TRUE;
}
static int __cdecl format(char* dest, const char* fmt, ...) {
    va_list args;
    va_start(args, fmt);
    Word value = va_arg(args, Word);
    va_end(args);
    Word offset = address(fmt) - address(image);
    check(offset == 0x26b60 || offset == 0x26b2c, "format address");
    check(dest == reinterpret_cast<char*>(image + 0x13d520), "diagnostic address");
    events.push_back({offset == 0x26b60 ? 2u : 3u, value});
    return std::snprintf(dest, 128, fmt, value);
}
static DWORD WINAPI unacquire(Word self) {
    check(self == address(device_a), "Unacquire owner");
    events.push_back({10, self});
    if (replace_device) word(0x795138) = address(device_b);
    return 0x80004005; // The caller ignores the HRESULT.
}
static DWORD WINAPI release(Word self) {
    Word kind = self == address(device_a) ? 11 : self == address(device_b) ? 12 : 13;
    check(kind != 13 || self == address(factory), "Release owner");
    events.push_back({kind, self});
    return 0;
}
static void WINAPI release_joy(Word index) { events.push_back({14, index}); }
static Word __cdecl free_descriptor(Word descriptor) {
    events.push_back({15, descriptor});
    return 0;
}
__declspec(naked) static void finish_scan() {
    __asm { pop edi } __asm { pop esi } __asm { pop ebx } __asm { ret }
}
__declspec(naked) static void finish_tail() {
    __asm { pop ebp } __asm { pop edi } __asm { pop esi } __asm { pop ebx } __asm { ret }
}
__declspec(naked) static void invoke_tail() {
    __asm { push ebx } __asm { push esi } __asm { push edi } __asm { push ebp }
    __asm { xor ebx, ebx } __asm { jmp dword ptr [tail_entry_address] }
}
static void expect_event(std::size_t index, Word kind, Word value) {
    check(index < events.size() && events[index].kind == kind && events[index].value == value,
          "event order or value");
}
static void scan_cases() {
    auto entry = reinterpret_cast<void(__cdecl*)()>(image + 0x14390);
    char* diagnostic = reinterpret_cast<char*>(image + 0x13d520);
    for (Word scenario = 0; scenario < 5; ++scenario) {
        std::memset(image + 0x1554a8, 0, 16 * 4);
        std::memset(image + 0x158388, 0, 16 * 4);
        std::memset(diagnostic, 0xa5, 128);
        word(0x161be0) = scenario == 0 ? 0 : scenario == 1 ? UINT32_MAX : scenario == 4 ? 1 : 4;
        if (scenario == 3) {
            word(0x1554a8 + 4) = 1; word(0x1554a8 + 12) = 2;
            word(0x158388 + 4) = 0x1234; word(0x158388 + 12) = UINT32_MAX;
        }
        if (scenario == 4) word(0x1554a8) = 1;
        events.clear(); entry();
        expect_event(0, 1, 0);
        if (scenario < 3) {
            check(events.size() == 1 && static_cast<unsigned char>(diagnostic[0]) == 0xa5,
                  "empty scan");
        } else if (scenario == 3) {
            check(events.size() == 4, "two objects");
            expect_event(1, 2, 0x1234); expect_event(2, 2, UINT32_MAX); expect_event(3, 3, 2);
            check(std::strcmp(diagnostic, "stdCloseGame: Queue has not deleted objects (2)!") == 0,
                  "two-object diagnostic");
        } else {
            check(events.size() == 3, "one object");
            expect_event(1, 2, 0); expect_event(2, 3, 1);
            check(std::strcmp(diagnostic, "stdCloseGame: Queue has not deleted objects (1)!") == 0,
                  "one-object diagnostic");
        }
        std::printf("S %u count=%08x calls=%zu diagnostic=%s\n", scenario, word(0x161be0),
                    events.size(), scenario < 3 ? "unchanged" : diagnostic);
        std::printf("B %u ", scenario);
        for (unsigned i = 0; i < 128; ++i) {
            std::printf("%02x", static_cast<unsigned char>(diagnostic[i]));
        }
        std::puts("");
    }
}
static void tail_cases() {
    table[2] = reinterpret_cast<Word>(&release);
    table[8] = reinterpret_cast<Word>(&unacquire);
    device_a[0] = device_b[0] = factory[0] = address(table);
    for (Word mask = 0; mask < 17; ++mask) {
        Word flags = mask == 16 ? 1 : mask;
        replace_device = mask == 16;
        word(0x795138) = flags & 1 ? address(device_a) : 0;
        word(0x795134) = flags & 2 ? address(factory) : 0;
        word(0x795234) = flags & 4 ? 1 : 0;
        word(0x795230) = 7;
        word(0x795160) = flags & 8 ? 0x12345678 : 0;
        events.clear(); invoke_tail();
        std::size_t i = 0;
        if (flags & 1) { expect_event(i++, 10, address(device_a));
            expect_event(i++, replace_device ? 12 : 11, address(replace_device ? device_b : device_a)); }
        if (flags & 2) expect_event(i++, 13, address(factory));
        if (flags & 4) expect_event(i++, 14, 7);
        if (flags & 8) expect_event(i++, 15, 0x12345678);
        check(i == events.size(), "tail call count");
        check(word(0x795138) == 0 && word(0x795134) == 0 && word(0x795234) == 0,
              "tail stores");
        check(word(0x795230) == 7 && word(0x795160) == (flags & 8 ? 0x12345678u : 0),
              "tail retained words");
        std::printf("T %02x calls=%zu replace=%u\n", mask, i, replace_device ? 1u : 0u);
    }
}
int main(int argc, char** argv) {
    check(argc == 2, "World3D.dll path");
    image = reinterpret_cast<unsigned char*>(LoadLibraryExA(argv[1], nullptr, DONT_RESOLVE_DLL_REFERENCES));
    check(image != nullptr, "load image");
    check(image[0x14390] == 0x53 && image[0x143ee] == 0xa1 && image[0x14428] == 0xa1 &&
          image[0x1448f] == 0xa1, "instruction boundaries");
    Word clip_address = reinterpret_cast<Word>(&clip), joy_address = reinterpret_cast<Word>(&release_joy);
    patch(0x20160, &clip_address, 4); patch(0x2001c, &joy_address, 4);
    branch(0x143c5, 0xe8, reinterpret_cast<void*>(&format));
    branch(0x143e6, 0xe8, reinterpret_cast<void*>(&format));
    branch(0x143ee, 0xe9, reinterpret_cast<void*>(&finish_scan));
    branch(0x170e0, 0xe9, reinterpret_cast<void*>(&free_descriptor));
    branch(0x1448f, 0xe9, reinterpret_cast<void*>(&finish_tail));
    tail_entry_address = address(image + 0x14428);
    scan_cases(); tail_cases();
    std::puts("OK");
    return 0;
}
