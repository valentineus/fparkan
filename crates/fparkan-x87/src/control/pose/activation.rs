//! Control.dll mesh scale and active-state history.

use crate::X87Stack;

const ONE: u32 = 0x3f80_0000;
const C3: u16 = 0x4000;

/// The two writable words of a physical provider row with native stride 0x2c.
pub trait ActivationPhysical {
    fn scaled_amounts(&mut self) -> (&mut u32, &mut u32);
}

/// Fields read and written by Control.dll RVA 0x9ee0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivationScale {
    pub scale: [u32; 3], // +0x53c..+0x544
    pub product: u32,    // +0x548
    /// The order used by the original stores is +0x590, +0x58c, +0x594.
    pub metrics: [u32; 3],
}

pub trait ActivationHost {
    type Error;

    /// Owner +0x24, virtual slot +0x38. The provider writes the three raw
    /// scale words even when mesh scaling is disabled.
    fn fetch_scale(&mut self, out: &mut [u32; 3], stack: &mut X87Stack) -> Result<(), Self::Error>;
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActivationError<E> {
    Host(E),
    MissingPhysical(u32),
    Backing { index: u32, capacity: u32 },
    CopySource { index: u32, available: usize },
    AllocationSize { capacity: u32, supplied: usize },
    MissingState(Option<u32>),
}

/// Control.dll RVA 0x9ee0. Keep the new product and the ratio in x87
/// precision. Only the native FST writes round the product to binary32.
///
/// # Errors
/// A failed scale provider or missing physical row leaves earlier writes and
/// the x87 stack visible at that boundary.
pub fn update_activation_scale_9ee0<H: ActivationHost, P: ActivationPhysical>(
    state: &mut ActivationScale,
    physical_count: u32,
    physical: &mut [P],
    stack: &mut X87Stack,
    host: &mut H,
) -> Result<(), ActivationError<H::Error>> {
    host.fetch_scale(&mut state.scale, stack)
        .map_err(ActivationError::Host)?;

    stack.fld_m32(state.product);
    stack.fld_m32(state.scale[2]);
    stack.fmul_m32(state.scale[1]);
    stack.fmul_m32(state.scale[0]);
    state.product = stack.fst_m32();
    stack.fdivrp_st1();
    // C3 selects equality and unordered results.
    if stack.fcom_m32(ONE) & C3 != 0 {
        stack.fstp_st0();
        return Ok(());
    }

    for index in 0..physical_count {
        let row = physical
            .get_mut(index as usize)
            .ok_or(ActivationError::MissingPhysical(index))?;
        let (first, second) = row.scaled_amounts();
        stack.fld_st(0);
        stack.fmul_m32(*first);
        *first = stack.fstp_m32();
        stack.fld_st(0);
        stack.fmul_m32(*second);
        *second = stack.fstp_m32();
    }
    stack.fld_st(0);
    stack.fmul_m32(state.metrics[0]);
    state.metrics[0] = stack.fstp_m32();
    stack.fld_st(0);
    stack.fmul_m32(state.metrics[1]);
    state.metrics[1] = stack.fstp_m32();
    stack.fmul_m32(state.metrics[2]);
    state.metrics[2] = stack.fstp_m32();
    Ok(())
}

/// The 0xa0-byte state copied by 0x3197e. The final word identifies the
/// contact table and remains shared with the source state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivationRecord<K: Copy> {
    pub words: [u32; 39],
    pub contacts: K,
}

/// Control.dll RVA 0x1220. The caller supplies the contact-table identity.
pub fn fallback_activation_words_01220() -> [u32; 39] {
    let mut words = [0; 39];
    words[1] = 0x0001_0001;
    words[7] = ONE;
    words[8] = 0x447a_0000;
    words[9..12].fill(0xff7f_ffff);
    words[12..15].fill(0x7f7f_ffff);
    words[15..18].fill(0xff7f_ffff);
    words[18..21].fill(0x7f7f_ffff);
    words[36..39].fill(u32::MAX);
    words
}

/// Owner fields used by the append and state copy at 0x3192c.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivationHistory<K: Copy> {
    pub state_index: u32, // +0xfc
    /// The full backing, including slots beyond the logical length.
    pub backing: Option<Vec<u32>>, // +0x36c
    pub length: u32,      // +0x370
    pub capacity: u32,    // +0x374
    pub physical_count: u32, // +0x394
    pub current: ActivationRecord<K>, // +0x100
}

/// The native allocator can return a null pointer. Its allocation contains
/// the original uninitialized words, which 0x05b40 leaves untouched.
pub trait ActivationAllocator {
    type Error;

    fn allocate_entries(&mut self, capacity: u32) -> Result<Option<Vec<u32>>, Self::Error>;

    /// Release the old backing after its logical prefix has been copied.
    fn release_entries(&mut self, _backing: Vec<u32>) {}
}

/// Control.dll RVA 0x05b40. A failed allocation still updates the logical
/// length. The old backing and capacity remain unchanged in that case.
///
/// # Errors
/// Reports an invalid host allocation or a source or destination access
/// outside the supplied backing.
pub fn resize_activation_history_05b40<K: Copy, H: ActivationAllocator>(
    state: &mut ActivationHistory<K>,
    requested: u32,
    host: &mut H,
) -> Result<(), ActivationError<H::Error>> {
    let capacity = requested.wrapping_sub(requested & 7).wrapping_add(8);
    if capacity > state.capacity {
        if let Some(mut backing) = host
            .allocate_entries(capacity)
            .map_err(ActivationError::Host)?
        {
            // The native malloc size is a wrapping 32-bit capacity * 4.
            let allocated_words = capacity.wrapping_mul(4) / 4;
            if backing.len() != allocated_words as usize {
                return Err(ActivationError::AllocationSize {
                    capacity,
                    supplied: backing.len(),
                });
            }
            if state.length != 0 {
                let old = state.backing.as_ref().ok_or(ActivationError::CopySource {
                    index: 0,
                    available: 0,
                })?;
                for index in 0..state.length {
                    let value =
                        old.get(index as usize)
                            .copied()
                            .ok_or(ActivationError::CopySource {
                                index,
                                available: old.len(),
                            })?;
                    let slot = backing
                        .get_mut(index as usize)
                        .ok_or(ActivationError::Backing { index, capacity })?;
                    *slot = value;
                }
            }
            if let Some(old) = state.backing.take() {
                host.release_entries(old);
            }
            state.capacity = capacity;
            state.backing = Some(backing);
        }
    }
    state.length = requested;
    Ok(())
}

/// Control.dll RVA 0x3192c..0x3197e. Append +0xfc, then copy the selected
/// state to +0x100. The contact-table identity is copied with the record.
///
/// # Errors
/// The append and any earlier allocation remain visible if the selected
/// state is missing. A None argument to read_record selects the fallback.
pub fn append_activation_3192c<K: Copy, H: ActivationAllocator>(
    state: &mut ActivationHistory<K>,
    host: &mut H,
    read_record: impl FnMut(Option<u32>) -> Option<ActivationRecord<K>>,
) -> Result<(), ActivationError<H::Error>> {
    let index = state.length;
    resize_activation_history_05b40(state, index.wrapping_add(1), host)?;
    let slot = state
        .backing
        .as_mut()
        .and_then(|backing| backing.get_mut(index as usize))
        .ok_or(ActivationError::Backing {
            index,
            capacity: state.capacity,
        })?;
    *slot = state.state_index;
    copy_selected_state(state, read_record)
}

/// Control.dll RVAs 0xc2fb..0xc37a. Publish the queue head as the current
/// ordinal, shift the remaining entries, shorten the queue, and copy the
/// selected physical record or fallback. Returns false for the empty queue.
///
/// # Errors
/// The visible head and any successful queue changes remain in place if a
/// later operation fails.
pub fn consume_activation_0c2fb<K: Copy, H: ActivationAllocator>(
    state: &mut ActivationHistory<K>,
    host: &mut H,
    read_record: impl FnMut(Option<u32>) -> Option<ActivationRecord<K>>,
) -> Result<bool, ActivationError<H::Error>> {
    if state.length == 0 {
        return Ok(false);
    }

    let backing = state.backing.as_mut().ok_or(ActivationError::Backing {
        index: 0,
        capacity: state.capacity,
    })?;
    state.state_index = *backing.first().ok_or(ActivationError::Backing {
        index: 0,
        capacity: state.capacity,
    })?;
    let remaining = state.length - 1;
    if remaining != 0 {
        if backing.len() < state.length as usize {
            return Err(ActivationError::CopySource {
                index: backing.len() as u32,
                available: backing.len(),
            });
        }
        backing.copy_within(1..state.length as usize, 0);
    }
    resize_activation_history_05b40(state, remaining, host)?;
    copy_selected_state(state, read_record)?;
    Ok(true)
}

fn copy_selected_state<K: Copy, E>(
    state: &mut ActivationHistory<K>,
    mut read_record: impl FnMut(Option<u32>) -> Option<ActivationRecord<K>>,
) -> Result<(), ActivationError<E>> {
    let selected = (state.state_index < state.physical_count).then_some(state.state_index);
    let source = read_record(selected).ok_or(ActivationError::MissingState(selected))?;
    state.current = source;
    Ok(())
}

#[cfg(test)]
mod tests;
