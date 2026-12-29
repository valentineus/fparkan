// Exercise iron3d.dll RVA 0x62370 with a controlled ngiGetClocks import.
// The import is changed only in this process and restored before unloading.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <wincrypt.h>
#include <cstdint>
#include <cstdlib>
#include <cstdio>
#include <cstring>
#include <cwchar>
#include <fcntl.h>
#include <io.h>
#pragma comment(lib, "advapi32.lib")

static_assert(sizeof(void*) == 4, "build this oracle for x86");

struct ClockRecord {
    std::uint32_t clock;
    std::uint32_t scale;
    std::uint32_t reserved;
};
static_assert(sizeof(ClockRecord) == 12);

static std::uint64_t samples[2];
static unsigned calls;

// x86 returns the 64-bit value in EDX:EAX.
extern "C" std::uint64_t __cdecl controlled_clock() {
    if (calls >= 2) std::abort();
    return samples[calls++];
}

using InitRecord = ClockRecord* (__fastcall *)(ClockRecord*);

static bool check_image(const wchar_t* path) {
    constexpr BYTE expected[32] = {
        0xd1, 0xdc, 0x4e, 0xa8, 0x53, 0x5e, 0x20, 0x69,
        0xb0, 0xa0, 0x5c, 0x9e, 0x8b, 0xe2, 0x72, 0x4d,
        0xd4, 0x38, 0xba, 0x44, 0xcc, 0xa7, 0xa8, 0x30,
        0x07, 0xd8, 0xb2, 0xe5, 0x0f, 0x9e, 0x35, 0xfa,
    };
    std::FILE* file = nullptr;
    if (_wfopen_s(&file, path, L"rb") || !file) return false;
    HCRYPTPROV provider = 0;
    HCRYPTHASH hash = 0;
    bool ok = CryptAcquireContextW(&provider, nullptr, nullptr, PROV_RSA_AES, CRYPT_VERIFYCONTEXT)
        && CryptCreateHash(provider, CALG_SHA_256, 0, 0, &hash);
    BYTE buffer[16384];
    while (ok) {
        const auto size = std::fread(buffer, 1, sizeof(buffer), file);
        if (size && !CryptHashData(hash, buffer, static_cast<DWORD>(size), 0)) ok = false;
        if (size < sizeof(buffer)) {
            if (std::ferror(file)) ok = false;
            break;
        }
    }
    BYTE actual[32];
    DWORD size = sizeof(actual);
    ok = ok && CryptGetHashParam(hash, HP_HASHVAL, actual, &size, 0)
        && size == sizeof(expected) && !std::memcmp(actual, expected, sizeof(expected));
    if (hash) CryptDestroyHash(hash);
    if (provider) CryptReleaseContext(provider, 0);
    std::fclose(file);
    return ok;
}

int wmain() {
    wchar_t root[MAX_PATH] = {};
    const DWORD size = GetEnvironmentVariableW(L"FPARKAN_GOG_ROOT", root, MAX_PATH);
    if (size >= MAX_PATH) return 2;
    if (!size) wcscpy_s(root, L"C:\\GOG Games\\Parkan - Iron Strategy");
    wchar_t path[MAX_PATH];
    if (swprintf_s(path, L"%s\\iron3d.dll", root) < 0) return 2;
    if (!check_image(path)) {
        std::fprintf(stderr, "iron3d.dll SHA-256 mismatch or unreadable\n");
        return 10;
    }
    HMODULE module = LoadLibraryExW(path, nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) {
        std::fprintf(stderr, "LoadLibraryExW failed: %lu\n", GetLastError());
        return 3;
    }
    auto* base = reinterpret_cast<std::uint8_t*>(module);
    const auto* dos = reinterpret_cast<const IMAGE_DOS_HEADER*>(base);
    const auto* pe = reinterpret_cast<const IMAGE_NT_HEADERS32*>(base + dos->e_lfanew);
    if (dos->e_magic != IMAGE_DOS_SIGNATURE || pe->Signature != IMAGE_NT_SIGNATURE
        || pe->FileHeader.Machine != IMAGE_FILE_MACHINE_I386
        || pe->OptionalHeader.SizeOfImage <= 0xe4178) return 4;
    auto init = reinterpret_cast<InitRecord>(base + 0x62370);
    auto** slot = reinterpret_cast<void**>(base + 0xe4178);
    void* original = *slot;
    DWORD protection;
    if (!VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &protection)) return 5;
    *slot = reinterpret_cast<void*>(&controlled_clock);
    DWORD ignored;
    if (!VirtualProtect(slot, sizeof(*slot), protection, &ignored)) return 5;
    _setmode(_fileno(stdin), _O_BINARY);
    _setmode(_fileno(stdout), _O_BINARY);
    int result = 0;
    while (true) {
        const std::size_t read = std::fread(samples, 1, sizeof(samples), stdin);
        if (!read && std::feof(stdin)) break;
        if (read != sizeof(samples)) { result = 6; break; }
        ClockRecord records[2] = {{0xa5a5a5a5, 0xa5a5a5a5, 0xa5a5a5a5},
                                  {0xa5a5a5a5, 0xa5a5a5a5, 0xa5a5a5a5}};
        const ClockRecord untouched = records[1];
        calls = 0;
        if (init(&records[0]) != &records[0] || calls != 1
            || std::memcmp(&records[1], &untouched, sizeof(untouched))) {
            result = 7; break;
        }
        const ClockRecord first = records[0];
        if (init(&records[1]) != &records[1] || calls != 2
            || std::memcmp(&records[0], &first, sizeof(first))) {
            result = 7; break;
        }
        if (std::fwrite(records, 1, sizeof(records), stdout) != sizeof(records)) {
            result = 8; break;
        }
    }
    if (!VirtualProtect(slot, sizeof(*slot), PAGE_READWRITE, &protection)) return 9;
    *slot = original;
    if (!VirtualProtect(slot, sizeof(*slot), protection, &ignored)) return 9;
    FreeLibrary(module);
    return result;
}
