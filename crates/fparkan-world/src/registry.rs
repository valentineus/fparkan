//! World3D.dll queue methods. Word zero is the pointer at RVA 0x1554a8.
//! Addresses in the table are opaque 32-bit values.

/// Distance in DWORDs between consecutive player tables.
pub const GROUP_WORDS: usize = 0xc7f8c / 4;
/// Offset of the exclusive upper bound, in DWORDs.
pub const LIMIT_WORD: usize = (0x161be0 - 0x1554a8) / 4;
/// Offset of the registration flags, in DWORDs.
pub const FLAGS_WORD: usize = (0x15b268 - 0x1554a8) / 4;
const PLAYER_BYTE: usize = 0x161028 - 0x1554a8;

/// World3D.dll RVA 0x7820. Queue vtable +0x28.
pub fn pack_object_id(class: u32, kind: u32, player: u32, index: u32) -> u32 {
    let tag = (class << 4) | (kind & 0xf);
    let high = (tag << 8) | (player & 0xff);
    (high << 16) | (index & 0xffff)
}

/// World3D.dll RVA 0x7860, GetIGObject. The diagnostic is at RVA 0x13d520.
/// Neither the type byte nor the saved ID is checked.
///
/// # Panics
/// The supplied image must contain the addressed bound and any selected pointer.
pub fn get_ig_object(groups: &[u32], id: u32, diagnostic: &mut [u8; 128]) -> u32 {
    if id == 0 {
        return 0;
    }
    let player = (id >> 16) & 0xff;
    let slot = id & 0xffff;
    if player >= 8 {
        let message = format!(
            "GetIGObject: Illegal player number : ObjID = 0x{id:08x}, PlayerN = 0x{player:08x}, Index = 0x{slot:08x}\n\0"
        );
        diagnostic[..message.len()].copy_from_slice(message.as_bytes());
        return 0;
    }
    let base = player as usize * GROUP_WORDS;
    let limit = groups
        .get(base + LIMIT_WORD)
        .expect("World3D.dll RVA 0x7860: missing slot limit");
    if slot >= *limit {
        return 0;
    }
    *groups
        .get(base + slot as usize)
        .expect("World3D.dll RVA 0x7860: missing slot pointer")
}

/// World3D.dll RVA 0x78e0. Reads even for zero IDs and slots past the current limit.
///
/// # Panics
/// The addressed word must be present in the image.
pub fn object_flags(groups: &[u32], id: u32) -> u32 {
    let base = ((id >> 16) & 0xff) as usize * GROUP_WORDS;
    let index = base + (id & 0xffff) as usize;
    *groups
        .get(FLAGS_WORD + index)
        .expect("World3D.dll RVA 0x78e0: missing flags")
}

/// World3D.dll RVA 0x7920. Returns the word index left in EAX.
///
/// # Panics
/// The addressed word must be present in the image.
pub fn set_object_flags(groups: &mut [u32], id: u32, new_flags: u32) -> u32 {
    let base = ((id >> 16) & 0xff) as usize * GROUP_WORDS;
    let index = base + (id & 0xffff) as usize;
    *groups
        .get_mut(FLAGS_WORD + index)
        .expect("World3D.dll RVA 0x7920: missing flags") = new_flags;
    index as u32
}

/// World3D.dll RVA 0x7990. The player stored with each slot occupies one byte.
///
/// # Panics
/// The addressed byte must be present in the image.
pub fn object_player(groups: &[u32], id: u32) -> u32 {
    let base = ((id >> 16) & 0xff) as usize * GROUP_WORDS;
    let byte = PLAYER_BYTE + (id & 0xffff) as usize;
    let word = groups
        .get(base + byte / 4)
        .expect("World3D.dll RVA 0x7990: missing player");
    u32::from(word.to_le_bytes()[byte % 4])
}

#[cfg(test)]
mod tests;
