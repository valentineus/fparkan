#pragma once

#include "gog_image.h"
#include <filesystem>

// These fixtures need the initialized Ngi32 FastProc table. Control and
// Terrain import each other. Check the four images used by the camera path
// and keep them open until the loader has resolved the imports.
enum class GogCameraImage { control, terrain };

inline HMODULE load_gog_camera_image(const wchar_t* path, GogCameraImage entry) {
    struct Image { const wchar_t* name; DWORD bytes; const char* sha256; };
    constexpr Image images[] = {
        {L"Control.dll", 299008, "bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e"},
        {L"Terrain.dll", 499712, "af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead"},
        {L"Ngi32.dll", 253952, "bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5"},
        {L"World3D.dll", 208896, "17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e"},
    };
    const std::filesystem::path dll(path);
    const unsigned index = entry == GogCameraImage::control ? 0 : 1;
    if (_wcsicmp(dll.filename().c_str(), images[index].name)) return nullptr;
    struct CheckedImage {
        std::vector<wchar_t> absolute;
        HANDLE handle{};
        ~CheckedImage() { if (handle) CloseHandle(handle); }
    } files[std::size(images)];
    for (size_t i = 0; i < std::size(images); ++i) {
        const auto file = dll.parent_path() / images[i].name;
        const auto digit = [](char c) { return c <= '9' ? c - '0' : c - 'a' + 10; };
        std::array<BYTE, 32> digest{};
        for (size_t j = 0; j < digest.size(); ++j) {
            const auto hex = images[i].sha256 + j * 2;
            digest[j] = static_cast<BYTE>(digit(hex[0]) * 16 + digit(hex[1]));
        }
        files[i].handle = open_gog_image(file.c_str(), images[i].bytes, digest, files[i].absolute);
        if (!files[i].handle) return nullptr;
    }
    const auto module = LoadLibraryExW(files[index].absolute.data(), nullptr,
                                       LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) return nullptr;
    for (const auto& file : files) {
        if (!GetModuleHandleW(file.absolute.data())) {
            FreeLibrary(module);
            return nullptr;
        }
    }
    return module;
}
