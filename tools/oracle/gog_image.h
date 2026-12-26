#pragma once

// Standalone x86 fixtures use fixed RVAs. Check the exact GOG image before
// loading it, keeping the file open for reading throughout the check and map.
#include <windows.h>
#include <bcrypt.h>
#include <array>
#include <vector>

#pragma comment(lib, "bcrypt.lib")

inline HMODULE map_gog_image(const wchar_t* path, DWORD size, const std::array<BYTE, 32>& expected) {
    static_assert(sizeof(void*) == 4, "The GOG fixtures require the x86 ABI");
    const DWORD capacity = GetFullPathNameW(path, 0, nullptr, nullptr);
    if (!capacity) return nullptr;
    std::vector<wchar_t> absolute(capacity);
    const DWORD length = GetFullPathNameW(path, capacity, absolute.data(), nullptr);
    if (!length || length >= capacity) return nullptr;

    std::vector<BYTE> bytes(size);
    const HANDLE file = CreateFileW(absolute.data(), GENERIC_READ, FILE_SHARE_READ, nullptr,
                                    OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (file == INVALID_HANDLE_VALUE) return nullptr;

    LARGE_INTEGER file_size{};
    DWORD count{};
    std::array<BYTE, 32> digest{};
    const bool matches =
        GetFileSizeEx(file, &file_size) && file_size.QuadPart == size &&
        ReadFile(file, bytes.data(), size, &count, nullptr) && count == size &&
        BCryptHash(BCRYPT_SHA256_ALG_HANDLE, nullptr, 0, bytes.data(), size, digest.data(),
                   static_cast<ULONG>(digest.size())) >= 0 &&
        digest == expected;
    const HMODULE image = matches
        ? LoadLibraryExW(absolute.data(), nullptr, DONT_RESOLVE_DLL_REFERENCES)
        : nullptr;
    CloseHandle(file);
    return image;
}
