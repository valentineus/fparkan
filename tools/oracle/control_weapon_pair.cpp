// Control.dll factory-24 mode setter, RVA 0x21090.
// Build in an x86 Native Tools prompt from the repository root.
// cl /nologo /std:c++20 /EHsc /O2 /W4 /WX /MT /Fotarget/oracle/control_weapon_pair.obj tools/oracle/control_weapon_pair.cpp /link /OUT:target/oracle/control_weapon_pair.exe
// Pass the absolute GOG Control.dll path and --batch for binary packets.

#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
// The caller ignores EAX. Capture its bits as an additional boundary diagnostic.
using SetMode = Word (__thiscall*)(void*, Word);

constexpr unsigned object_bytes = 0xa4;
constexpr unsigned guard_bytes = 16;
constexpr unsigned max_steps = 6;
constexpr Word vtable_rva = 0x3c448;

template<typename T> T read(const void* address, unsigned offset) {
    T value;
    std::memcpy(&value, static_cast<const BYTE*>(address) + offset, sizeof(T));
    return value;
}

template<typename T> void write(void* address, unsigned offset, T value) {
    std::memcpy(static_cast<BYTE*>(address) + offset, &value, sizeof(T));
}

struct BatchInput {
    std::array<BYTE, object_bytes + guard_bytes> image;
    Word count;
    std::array<Word, max_steps> requests;
};

struct Step {
    std::array<BYTE, object_bytes + guard_bytes> image;
    Word eax;
};

using BatchOutput = std::array<Step, max_steps>;
static_assert(sizeof(BatchInput) == 208);
static_assert(sizeof(Step) == 184);
static_assert(sizeof(BatchOutput) == 1104);

bool run_case(BYTE* dll, const BatchInput& input, BatchOutput& output) {
    if (input.count == 0 || input.count > max_steps || read<Word>(input.image.data(), 0) != vtable_rva)
        return false;
    const auto* vtable = dll + vtable_rva;
    if (read<const BYTE*>(vtable, 0x0c) != dll + 0x21090) return false;
    const auto set_mode = read<SetMode>(vtable, 0x0c);
    // The setter accesses only its own four DWORD fields. The other bytes and
    // the trailing guard remain in the same contiguous storage for every call.
    alignas(16) auto image = input.image;
    write(image.data(), 0, vtable);
    for (unsigned index = 0; index < input.count; ++index) {
        auto& step = output[index];
        step.eax = set_mode(image.data(), input.requests[index]);
        if (read<const BYTE*>(image.data(), 0) != vtable) return false;
        step.image = image;
        // Only the established vtable address is normalized on the wire.
        write(step.image.data(), 0, vtable_rva);
    }
    return true;
}

int run_batch(BYTE* dll) {
    if (_setmode(_fileno(stdin), _O_BINARY) == -1 || _setmode(_fileno(stdout), _O_BINARY) == -1) return 5;
    BatchInput input;
    for (;;) {
        const auto bytes = std::fread(&input, 1, sizeof(input), stdin);
        if (bytes == 0 && std::feof(stdin)) return std::fflush(stdout) == 0 ? 0 : 5;
        if (bytes != sizeof(input)) return 6;
        BatchOutput output{};
        if (!run_case(dll, input, output)) return 7;
        if (std::fwrite(&output, 1, sizeof(output), stdout) != sizeof(output)) return 5;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 3 || std::wcscmp(argv[2], L"--batch") != 0) return 1;
    // This leaf accesses only its own fields and has no imports.
    const auto library = map_gog_image(argv[1], 299008, {
        0xbc, 0xb8, 0x63, 0x18, 0x08, 0x90, 0x28, 0x54,
        0x8a, 0x17, 0x8b, 0x03, 0xa2, 0x1a, 0xcc, 0xdc,
        0xe1, 0x5d, 0xf0, 0xcc, 0x85, 0xdd, 0xd9, 0x16,
        0x74, 0xcf, 0x3c, 0x2f, 0x55, 0x01, 0x2c, 0x6e,
    });
    if (!library) return 2;
    return run_batch(reinterpret_cast<BYTE*>(library));
}
