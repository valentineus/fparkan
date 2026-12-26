#pragma once

#include "gog_image.h"
#include <filesystem>

// Resolve AniMesh's circular imports normally. Keep the checked GOG images
// open while the Windows loader resolves them and initializes g_FastProc.
inline HMODULE load_gog_animesh_image(const wchar_t* path) {
    struct Image { const wchar_t* name; DWORD size; const char* sha256; };
    constexpr Image images[] = {
        {L"AniMesh.dll", 172032, "65659bf67f20e5be77d67a5b2f59968f61b94293143807fa59ca451c560c4f7e"},
        {L"Behavior.dll", 446464, "ddfbdbde07832358fe6e35e01c8dba9b58e7313789498b6049ed51d4ed9baf99"},
        {L"ArealMap.dll", 294912, "a25f9254ebb339d70e2e07c8121950191e9584ca0858d8e9c2e2b6c671edf6ea"},
        {L"Wizard.dll", 77824, "9916de6fb6c06dbc0b2b97f81c658e64618a89a613b8cf0819be5792ea8b0e13"},
        {L"Effect.dll", 163840, "386a3e8db1ce23f61957825d633c7dae1ed40c25cab0cf10a534385fd7cee789"},
        {L"World3D.dll", 208896, "17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e"},
        {L"Ngi32.dll", 253952, "bab9840d94f4e4e74ffc26677724fa896cf4823845504d09a9e025f80016edf5"},
        {L"Terrain.dll", 499712, "af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead"},
        {L"Control.dll", 299008, "bcb86318089028548a178b03a21accdce15df0cc85ddd91674cf3c2f55012c6e"},
        {L"ai.dll", 364544, "c19cd6cd31cd2896f8c4ba0f0e700dd3408aec8182daaf4863d98a7d233a2abc"},
        {L"Joystick.dll", 32768, "f57022573022fc45025bb3e4b62a0888239fd81b982bc3fa6adf17389c9f3b56"},
        {L"Net.dll", 94208, "9193e9436064b0b3044f7e5f22b985e196e5ec96d0fa873e82d56b35ec32faad"},
    };
    const std::filesystem::path dll(path);
    if (_wcsicmp(dll.filename().c_str(), images[0].name)) return nullptr;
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
        files[i].handle = open_gog_image(file.c_str(), images[i].size, digest, files[i].absolute);
        if (!files[i].handle) return nullptr;
    }
    const HMODULE module = LoadLibraryExW(files[0].absolute.data(), nullptr, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) return nullptr;
    for (const auto& file : files) {
        if (!GetModuleHandleW(file.absolute.data())) {
            FreeLibrary(module);
            return nullptr;
        }
    }
    return module;
}
