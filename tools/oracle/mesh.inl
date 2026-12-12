namespace mesh {
uint32_t word(const BYTE* p)
{
    uint32_t value;
    std::memcpy(&value, p, 4);
    return value;
}

bool valid(uint32_t abi, const BYTE* packet, uint32_t length)
{
    if (abi == pointPolyAbi) {
        if (length < 28) return false;
        const auto count = static_cast<int32_t>(word(packet + 24));
        if (count <= 0) return length == 28;
        if (length != 28 + uint64_t(count) * 16) return false;
        for (int32_t i = 0; i < count; ++i) {
            if (word(packet + 28 + i * 4) != length - 12 * (i + 1)) return false;
        }
        return true;
    }
    // 0xdc-byte context, Batch20, type 7, three vertices, three indices.
    if (length != 0x12c || word(packet + 0x0c) != 0xdc || word(packet + 0x10) != 0xf0
        || word(packet + 0x14) != 0x100 || word(packet + 0x18) != 0x124) return false;
    uint16_t indices[3];
    std::memcpy(indices, packet + 0x124, sizeof(indices));
    return indices[0] < 3 && indices[1] < 3 && indices[2] < 3;
}

void relocate(uint32_t abi, BYTE* packet, uint32_t delta)
{
    if (abi == pointPolyAbi) {
        const auto count = static_cast<int32_t>(word(packet + 24));
        for (int32_t i = 0; i < count; ++i) rebase(packet + 28 + i * 4, delta);
    } else {
        for (int i = 0; i < 4; ++i) rebase(packet + 0x0c + i * 4, delta);
        for (int i = 0; i < 3; ++i) rebase(packet + 0x2c + i * 4, delta);
    }
}

Status invoke(uint32_t abi, void* entry, BYTE* imports, BYTE* packet, uint16_t& control, uint32_t& result)
{
    // Both images were checked against the manifest and mapped without DllMain.
    // Supply just the two imported addresses used by the triangle callback.
    DWORD protection = 0;
    BYTE saved[0x14];
    void* fast[0xb4 / 4 + 1] = {};
    uint32_t scale = 0;
    constexpr auto scaleOffset = 0x269c0 - 0x200e4;
    if (imports) {
        auto ngi = reinterpret_cast<BYTE*>(GetModuleHandleW(L"Ngi32.dll"));
        if (!ngi || word(ngi + 0x37224) != 0) return Status::invalidMemory;
        if (!VirtualProtect(imports, sizeof(saved), PAGE_READWRITE, &protection)) {
            return Status::importProtectionChangeFailed;
        }
        std::memcpy(saved, imports, sizeof(saved));
        auto polygon = ngi + 0x1e60;
        std::memcpy(imports, &polygon, 4);
        if (abi == aniTriangleAbi) {
            fast[0xb4 / 4] = ngi + 0x1d560;
            auto table = &fast[0];
            std::memcpy(imports + 0x10, &table, 4);
            scale = word(imports + scaleOffset);
            reinterpret_cast<void (__cdecl *)()>(imports - 0x200e4 + 0x11eb0)();
        }
    }

    const uint32_t base = reinterpret_cast<uint32_t>(packet);
    relocate(abi, packet, base);
    if (abi == pointPolyAbi) {
        using Inside = uint32_t (__stdcall *)(void*, void*, int32_t, void*);
        result = reinterpret_cast<Inside>(entry)(packet, packet + 28,
            static_cast<int32_t>(word(packet + 24)), packet + 12);
    } else {
        using Visit = BYTE (__thiscall *)(void*);
        result = reinterpret_cast<Visit>(entry)(packet);
    }
    control = readControlWord();
    relocate(abi, packet, 0u - base);
    if (imports) {
        if (abi == aniTriangleAbi) std::memcpy(imports + scaleOffset, &scale, 4);
        std::memcpy(imports, saved, sizeof(saved));
        DWORD ignored;
        if (!VirtualProtect(imports, sizeof(saved), protection, &ignored)) {
            return Status::importProtectionRestoreFailed;
        }
    }
    return Status::success;
}
} // namespace mesh
