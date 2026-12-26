// Control.dll 0x23ab0. Device and owner pointers are reconstructed locally.
namespace controlCameraMotion {

struct Packet {
    BYTE device[0xd8], owner[0xe8];
    uint32_t vector[3], status, tags;
    BYTE st[80];
};
static_assert(sizeof(Packet) == 548);

Status invoke(void* entry, BYTE* memory, BYTE* packet, uint32_t& result)
{
    if (memory) return Status::invalidMemory;
    const auto base = reinterpret_cast<uintptr_t>(entry) - 0x23ab0;
    uint32_t half, scale, threshold;
    std::memcpy(&half, reinterpret_cast<const void*>(base + 0x3b190), 4);
    std::memcpy(&scale, reinterpret_cast<const void*>(base + 0x3c700), 4);
    std::memcpy(&threshold, reinterpret_cast<const void*>(base + 0x3c764), 4);
    if (half != 0x3f000000 || scale != 0x3a83126f || threshold != 0x3e99999a) {
        return Status::invalidMemory;
    }
    alignas(16) Packet p;
    std::memcpy(&p, packet, sizeof(p));
    uint32_t ownerPointer;
    std::memcpy(&ownerPointer, p.device + 0x3c, 4);
    // The packet uses a zero for the device's owner pointer. Exceptions are
    // masked; avoid loading an image with an unmasked pending exception.
    if (ownerPointer || (p.status & 0xffff8080) || (p.tags & 0xffff0000)) {
        return Status::invalidPacket;
    }
    const auto owner = reinterpret_cast<uint32_t>(p.owner);
    std::memcpy(p.device + 0x3c, &owner, 4);

    FLOATING_SAVE_AREA fp = {};
    fp.ControlWord = 0x007f;
    fp.StatusWord = p.status;
    fp.TagWord = p.tags;
    std::memcpy(fp.RegisterArea, p.st, sizeof(p.st));
    BYTE* device = p.device;
    uint32_t* vector = p.vector;
    uint32_t stackDelta;
    __asm {
        mov esi, esp
        frstor fp
        mov ecx, device
        push vector
        call entry
        mov edx, esp
        mov esp, esi
        sub edx, esi
        mov stackDelta, edx
        fnsave fp
        fldcw word ptr fp
    }
    if (stackDelta) return Status::invalidEntry;
    uint32_t actualOwner;
    std::memcpy(&actualOwner, p.device + 0x3c, 4);
    if (actualOwner != owner) return Status::invalidMemory;
    std::memset(p.device + 0x3c, 0, 4);
    p.status = fp.StatusWord & 0xffff;
    p.tags = fp.TagWord & 0xffff;
    std::memcpy(p.st, fp.RegisterArea, sizeof(p.st));
    std::memcpy(packet, &p, sizeof(p));
    result = 0;
    return Status::success;
}

} // namespace controlCameraMotion
