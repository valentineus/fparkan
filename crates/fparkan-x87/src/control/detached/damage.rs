//! Control.dll effect-input records and word copies.

/// An access outside the supplied backing storage. Addresses are offsets
/// relative to the supplied table or byte buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectInputError {
    Read { rva: u32, address: u32 },
    Write { rva: u32, address: u32 },
}

impl std::fmt::Display for EffectInputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Read { rva, address } => {
                write!(f, "Control.dll RVA {rva:#x}: missing read at {address:#x}")
            }
            Self::Write { rva, address } => {
                write!(f, "Control.dll RVA {rva:#x}: missing write at {address:#x}")
            }
        }
    }
}

impl std::error::Error for EffectInputError {}

/// Control.dll RVA 0xa200. The unsigned count check precedes the table read.
pub fn lookup_effect_a200(
    entries: &[u32],
    active_count: u32,
    index: u32,
) -> Result<u32, EffectInputError> {
    if index >= active_count {
        return Ok(0);
    }
    // The native scaled address wraps at 32 bits.
    let address = index.wrapping_mul(4);
    entries
        .get((address / 4) as usize)
        .copied()
        .ok_or(EffectInputError::Read {
            rva: 0xa20e,
            address,
        })
}

/// Control.dll RVA 0x129f0. Bytes +0x18 through +0x1b retain their values.
pub fn initialize_damage_record_129f0(row: &mut [u8; 0x48], descriptor: u32) -> &mut [u8; 0x48] {
    for (offset, word) in [
        (0x00, descriptor),
        (0x04, 0),
        (0x08, 0xffff_fffe),
        (0x0c, 0),
        (0x10, 0xffff_fffe),
        (0x14, 0xffff_ffff),
    ] {
        row[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
    }
    row[0x1c..0x44].fill(0);
    row[0x44..0x48].fill(0xff);
    row
}

/// Control.dll RVA 0x125f0. Store the two supplied words in order.
pub fn set_scene_node_125f0(dst: &mut [u8; 8], scene: u32, ordinal: u32) -> &mut [u8; 8] {
    dst[..4].copy_from_slice(&scene.to_le_bytes());
    dst[4..].copy_from_slice(&ordinal.to_le_bytes());
    dst
}

fn copy_words<const N: usize>(
    memory: &mut [u8],
    dst: u32,
    src: u32,
    accesses: [(u32, u32); N],
) -> Result<u32, EffectInputError> {
    for (i, (read_rva, write_rva)) in accesses.into_iter().enumerate() {
        let delta = (i as u32).wrapping_mul(4);
        let read = src.wrapping_add(delta);
        let word: [u8; 4] = memory
            .get(read as usize..)
            .and_then(|tail| tail.get(..4))
            .ok_or(EffectInputError::Read {
                rva: read_rva,
                address: read,
            })?
            .try_into()
            .unwrap();
        let write = dst.wrapping_add(delta);
        let target = memory
            .get_mut(write as usize..)
            .and_then(|tail| tail.get_mut(..4))
            .ok_or(EffectInputError::Write {
                rva: write_rva,
                address: write,
            })?;
        target.copy_from_slice(&word);
    }
    Ok(dst)
}

/// Control.dll RVA 0x12610. Each word is read immediately before its write.
pub fn copy_scene_node_12610(
    memory: &mut [u8],
    dst: u32,
    src: u32,
) -> Result<u32, EffectInputError> {
    copy_words(memory, dst, src, [(0x12616, 0x12618), (0x1261a, 0x1261d)])
}

/// Control.dll RVA 0x12630. Overlapping words use the live buffer contents.
pub fn copy_vector_12630(memory: &mut [u8], dst: u32, src: u32) -> Result<u32, EffectInputError> {
    copy_words(
        memory,
        dst,
        src,
        [(0x12636, 0x12638), (0x1263a, 0x1263d), (0x12640, 0x12643)],
    )
}

#[cfg(test)]
#[path = "damage/tests.rs"]
mod tests;
