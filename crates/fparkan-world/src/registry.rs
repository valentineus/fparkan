//! World3D.dll queue methods. Word zero is the pointer at RVA 0x1554a8.
//! Addresses in the table are opaque 32-bit values.

pub mod deletion;
pub mod dispatch;
pub mod factory;
pub mod registration;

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

/// World3D keeps the player number, the Net identifier and the current
/// network mode in separate globals.
#[derive(Default)]
pub struct QueuePlayer {
    pub number_a5940: u32,
    pub local_id_13b2fc: u32,
    pub mode_2a470: u32,
}

impl QueuePlayer {
    /// World3D.dll RVA 0x9110, GetNetPlayerNum. Callers apply their own masks.
    pub fn get_net_player_num_9110(&self) -> u32 {
        self.number_a5940
    }

    /// World3D.dll RVA 0x54cb and 0x54d5, store the selected group's state.
    ///
    /// # Panics
    /// Both effective addresses must be present in the queue's group table.
    pub fn activate_group_54cb(&self, groups: &mut [u32]) {
        // The multiplication and effective addresses wrap at 32 bits on x86.
        let offset = self.number_a5940.wrapping_mul((GROUP_WORDS * 4) as u32);
        for (address, value, rva) in [(0x161be8u32, 1, 0x54cb), (0x161be4, 0, 0x54d5)] {
            let index = offset.wrapping_add(address - 0x1554a8) / 4;
            *groups.get_mut(index as usize).unwrap_or_else(|| {
                panic!("World3D.dll RVA {rva:#x}: unmapped group word {index:#x}")
            }) = value;
        }
    }
}

/// World3D.dll RVA 0x5230, GetQueue.
pub fn get_queue_5230(count: u32, queue: u32) -> u32 {
    u32::from((count as i32) <= 0).wrapping_sub(1) & queue
}

/// World3D.dll RVA 0x55e0, queue vtable +0x90.
pub fn network_interface_55e0(heap: &fparkan_x87::ngi32::driver::Heap, queue: u32) -> u32 {
    heap.word(queue.wrapping_add(0xc), 0x55e4)
}

/// World3D.dll RVA 0x7a00, queue vtable +0x34.
/// Word zero of classes is the count at VA 0x1003a758.
pub fn class_objects_7a00(classes: &[u32], kind: u32, count: &mut u32) -> u32 {
    let mut ecx = kind.wrapping_add(kind.wrapping_mul(2));
    ecx = ecx.wrapping_add(ecx.wrapping_mul(4));
    ecx = ecx.wrapping_add(ecx.wrapping_mul(4));
    ecx = ecx.wrapping_add(ecx.wrapping_mul(4));
    let eax = kind.wrapping_add(ecx.wrapping_mul(8)) << 2;
    *count = *classes
        .get((eax / 4) as usize)
        .expect("World3D.dll RVA 0x7a1a: missing class count");
    0x1003a75c_u32.wrapping_add(eax)
}

/// World3D.dll RVA 0x79d0, queue vtable +0x30.
pub fn first_landscape_79d0(
    this: u32,
    query: impl FnOnce(u32, u32, &mut u32) -> u32,
    read: impl FnOnce(u32) -> u32,
) -> u32 {
    let mut count = this;
    let pointer = query(this, 1, &mut count);
    if count == 0 {
        return 0;
    }
    read(pointer)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod queue_tests;
