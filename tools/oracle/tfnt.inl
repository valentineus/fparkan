namespace tfnt {
// Renderer and arguments, font object, then the bytes read by slot 0x18.
constexpr uint32_t textOffset = 0x80 + 0x1060;

Status invoke(void* entry, BYTE* table, BYTE* packet, uint32_t length,
    uint16_t& control, uint32_t& value)
{
    uint32_t slot = 0;
    for (; slot < 0x28; slot += 4) {
        if (*reinterpret_cast<void**>(table + slot) == entry) break;
    }
    BYTE* font = packet + 0x80;
    const auto base = reinterpret_cast<uint32_t>(packet);
    uint32_t arg;
    std::memcpy(&arg, packet, 4);
    using Query = uint32_t (__fastcall *)(BYTE*, uint32_t, uint32_t*);
    using Colors = BYTE* (__stdcall *)(BYTE*, BYTE*, BYTE*);
    using Get = uint32_t (__stdcall *)(BYTE*);
    using Set = BYTE* (__stdcall *)(BYTE*, uint32_t);
    using Measure = uint32_t (__stdcall *)(BYTE*, BYTE*, int32_t);
    using Depth = uint32_t (__stdcall *)(BYTE*, uint32_t);
    switch (slot) {
    case 0: {
        uint32_t output;
        std::memcpy(&output, packet + 8, 4);
        value = reinterpret_cast<Query>(entry)(font, arg, &output);
        if (value) output -= base;
        std::memcpy(packet + 8, &output, 4);
        break;
    }
    case 8:
        value = reinterpret_cast<uint32_t>(reinterpret_cast<Colors>(entry)(font,
            packet[4] & 1 ? packet + 0x40 : nullptr, packet[4] & 2 ? packet + 0x58 : nullptr)) - base;
        break;
    case 0x0c:
    case 0x10:
        value = reinterpret_cast<Get>(entry)(font);
        break;
    case 0x14:
    case 0x20:
        value = reinterpret_cast<uint32_t>(reinterpret_cast<Set>(entry)(font, arg)) - base;
        break;
    case 0x18: {
        BYTE* text = packet + textOffset;
        const auto count = static_cast<int32_t>(arg);
        if (count > static_cast<int32_t>(length - textOffset) ||
            (!count && !std::memchr(text, 0, length - textOffset))) return Status::invalidPacket;
        value = reinterpret_cast<Measure>(entry)(font, text, count);
        break;
    }
    case 0x24: {
        uint32_t renderer;
        std::memcpy(&renderer, font + 0x1044, 4);
        if (renderer) return Status::invalidPacket;
        std::memcpy(font + 0x1044, &base, 4);
        value = reinterpret_cast<Depth>(entry)(font, arg);
        std::memcpy(&renderer, font + 0x1044, 4);
        renderer -= base;
        std::memcpy(font + 0x1044, &renderer, 4);
        break;
    }
    default:
        return Status::invalidEntry;
    }
    control = readControlWord();
    return Status::success;
}
}
