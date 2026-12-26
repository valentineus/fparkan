// World3D.dll manual profile loader. MSVC x86, /std:c++20 /O2 /W4 /WX /MT.
#include "gog_image.h"
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <io.h>

using Word = std::uint32_t;
using LoadProfile = Word (__cdecl*)(const char*, Word);

struct Request {
    std::int32_t joystick_count;
    // The high bit asks the oracle to start with a fresh profile for this case.
    Word length;
    std::array<char, 32> name;
};
static_assert(sizeof(Request) == 40);

constexpr std::size_t profile_size = 0xc7a4;
constexpr std::size_t links_start = 0x88d4;
constexpr std::size_t links_end = 0xc754;

static bool snapshot(const BYTE* profile, std::array<BYTE, profile_size>& output) {
    constexpr std::array<std::size_t, 3> first{0x28, 0x442c, 0x6630};
    constexpr std::array<std::size_t, 3> capacity{128, 64, 64};
    constexpr std::size_t row_size = 0x88;
    std::memcpy(output.data(), profile, output.size());
    const auto base = reinterpret_cast<std::uintptr_t>(profile);
    for (std::size_t slot = links_start; slot < links_end; slot += sizeof(Word)) {
        Word raw;
        std::memcpy(&raw, output.data() + slot, sizeof(raw));
        if (!raw) continue;
        const auto pointer = static_cast<std::uintptr_t>(raw);
        if (pointer < base) return false;
        const auto offset = pointer - base;
        bool valid = false;
        for (std::size_t device = 0; device < first.size(); ++device) {
            if (offset >= first[device] && offset < first[device] + row_size * capacity[device] &&
                (offset - first[device]) % row_size == 0) {
                valid = true;
                break;
            }
        }
        if (!valid) return false;
        const Word relative = static_cast<Word>(offset);
        std::memcpy(output.data() + slot, &relative, sizeof(relative));
    }
    return true;
}

static bool run(BYTE* world) {
    const auto load = reinterpret_cast<LoadProfile>(world + 0xb4d0);
    for (;;) {
        Request request{};
        const std::size_t count = std::fread(&request, 1, sizeof(request), stdin);
        if (!count && std::feof(stdin)) return std::fflush(stdout) == 0;
        const bool fresh = (request.length & 0x80000000u) != 0;
        request.length &= 0x7fffffffu;
        if (count != sizeof(request) || !request.length || request.length >= request.name.size())
            return false;
        for (Word i = 0; i < request.length; ++i) {
            const char c = request.name[i];
            if (!c || c == '\\' || c == '/' || c == ':') return false;
        }
        request.name[request.length] = 0;
        const DWORD attributes = GetFileAttributesA(request.name.data());
        if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_DIRECTORY)) return false;
        std::memcpy(world + 0x79522c, &request.joystick_count, sizeof(request.joystick_count));
        if (fresh) std::memset(world + 0xa5948, 0, profile_size);
        const Word result = load(request.name.data(), 0);
        std::array<BYTE, profile_size> output{};
        if (!snapshot(world + 0xa5948, output)) return false;
        if (std::fwrite(&result, sizeof(result), 1, stdout) != 1 ||
            std::fwrite(output.data(), 1, output.size(), stdout) != output.size()) return false;
    }
}

int wmain(int argc, wchar_t** argv) {
    if (argc != 2) return 1;
    constexpr std::array<BYTE, 32> sha{
        0x17,0xe4,0xa3,0x08,0x9b,0x25,0x83,0xa8,0xcf,0x23,0x56,0xc9,0xdb,0x03,0x90,0xb1,
        0xab,0xa1,0x38,0x35,0x6a,0x09,0x13,0x0d,0x79,0xb4,0xe7,0xe4,0x79,0x1d,0xa6,0x1e,
    };
    std::vector<wchar_t> absolute;
    const HANDLE file = open_gog_image(argv[1], 208896, sha, absolute);
    if (!file) return 2;
    SetErrorMode(SEM_NOGPFAULTERRORBOX | SEM_FAILCRITICALERRORS);
    const HMODULE module = LoadLibraryExW(absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) { CloseHandle(file); return 3; }
    if (_setmode(_fileno(stdin), _O_BINARY) < 0 || _setmode(_fileno(stdout), _O_BINARY) < 0) {
        FreeLibrary(module); CloseHandle(file); return 4;
    }
    const bool ok = run(reinterpret_cast<BYTE*>(module));
    FreeLibrary(module);
    CloseHandle(file);
    return ok ? 0 : 5;
}
