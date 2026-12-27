//! Control.dll +0xebc0, the damage ingress and recipient dispatch.

use super::shield_absorb::{absorb_shield_damage_ff00, ShieldAbsorbHost};
use crate::X87Stack;

/// The live owner, scene, shield, and damage recipients used by +0xebc0.
/// Addresses are 32-bit tokens. Calls may change any subsequently read storage.
pub trait DamageIngressHost: ShieldAbsorbHost {
    /// Read one byte without widening the memory access.
    fn read_byte(&mut self, address: u32) -> Result<u8, Self::Error>;
    /// Initial contents of the uninitialized reverse-query stack word.
    fn reverse_scratch(&mut self) -> u32;
    /// Create storage for the 0x48-byte stack copy, distinct from live objects.
    fn open_record(&mut self, words: [u32; 18]) -> Result<u32, Self::Error>;
    /// End the lifetime of the copy after the last call, including on failure.
    fn close_record(&mut self, address: u32);

    /// Scene virtual slot +0x34.
    fn notify_scene(
        &mut self,
        scene: u32,
        first: u32,
        second: u32,
        source_id: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Shield virtual slots +0x0c, +0x20 and +0x18.
    fn reverse_count(&mut self, shield: u32, stack: &mut X87Stack) -> Result<u32, Self::Error>;
    fn reverse_kind(
        &mut self,
        shield: u32,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn reverse_query(
        &mut self,
        shield: u32,
        index: u32,
        selector: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<u8, Self::Error>;
    /// Owner's primary interface query for IID 0x17, then its slot +0x38.
    fn query_owner(
        &mut self,
        owner: u32,
        iid: u32,
        value: &mut u32,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn reverse_commit(
        &mut self,
        receiver: u32,
        index: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Control.dll +0x10030 and the owner's virtual slot +0x64.
    fn prepare_recipient(
        &mut self,
        owner: u32,
        index: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn dispatch_recipient(
        &mut self,
        owner: u32,
        index: u32,
        record: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    /// Control.dll +0x11130 and +0x11220, respectively.
    fn enable_recipient(
        &mut self,
        owner: u32,
        index: u32,
        flag: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
    fn reset_recipient(
        &mut self,
        owner: u32,
        index: u32,
        flag: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error>;
}

fn copy_record<H: DamageIngressHost>(
    host: &mut H,
    source: u32,
    type_pointer: u32,
    kind: u32,
) -> Result<u32, H::Error> {
    let mut words = [0; 18];
    words[0] = type_pointer;
    // The type pointer was loaded before the copy. The two blocks use
    // different load orders in the original.
    let order: [usize; 17] = if kind == 2 {
        [2, 3, 1, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 12, 17, 15, 16]
    } else {
        [1, 2, 4, 3, 5, 6, 7, 8, 9, 10, 11, 13, 14, 12, 16, 15, 17]
    };
    for index in order {
        words[index] = host.read_word(source.wrapping_add(index as u32 * 4))?;
    }
    host.open_record(words)
}

fn reverse_shield<H: DamageIngressHost>(
    host: &mut H,
    receiver: u32,
    source: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let shield = host.read_word(receiver.wrapping_add(0x34))?;
    if shield == 0 || host.read_word(receiver.wrapping_add(0x4c))? != 3 {
        return Ok(());
    }
    if host.read_word(source.wrapping_add(0x0c))? == 0
        || host.read_word(source.wrapping_add(0x10))? == u32::MAX - 1
        || host.read_word(source.wrapping_add(0x14))? == u32::MAX
    {
        return Ok(());
    }
    let mut index = host.reverse_count(shield, stack)?.wrapping_sub(1);
    let mut value = host.reverse_scratch();
    while index != u32::MAX {
        let shield = host.read_word(receiver.wrapping_add(0x34))?;
        if host.reverse_kind(shield, index, stack)? == 0x0c {
            let shield = host.read_word(receiver.wrapping_add(0x34))?;
            if host.reverse_query(shield, index, 0x200, &mut value, stack)? != 0
                && value == host.read_word(source.wrapping_add(0x10))?
            {
                let owner = receiver.wrapping_sub(4);
                let mut target = 0;
                if host.query_owner(owner, 0x17, &mut target, stack)? != 0 {
                    host.reverse_commit(target, index, stack)?;
                }
                break;
            }
        }
        index = index.wrapping_sub(1);
    }
    Ok(())
}

fn dispatch_area<H: DamageIngressHost>(
    host: &mut H,
    receiver: u32,
    source: u32,
    record: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    if host.read_byte(receiver.wrapping_add(0x5ac))? != 0 {
        return Ok(());
    }
    let scene = host.read_word(receiver.wrapping_add(0x18))?;
    let id = host.scene_id(scene, stack)?;
    if id == host.read_word(source.wrapping_add(0x18))? {
        return Ok(());
    }
    let owner = receiver.wrapping_sub(4);
    let mut index = 0_u32;
    while index < host.read_word(receiver.wrapping_add(0x55c))? {
        host.prepare_recipient(owner, index, record, stack)?;
        index = index.wrapping_add(1);
        // The original reads the count after each callback.
    }
    index = 0;
    while index < host.read_word(receiver.wrapping_add(0x55c))? {
        let rows = host.read_word(receiver.wrapping_add(0x558))?;
        let flag = rows
            .wrapping_add(index.wrapping_mul(0x2c))
            .wrapping_add(0x28);
        if host.read_byte(flag)? & 0x10 != 0 {
            host.dispatch_recipient(owner, index, record, stack)?;
        }
        index = index.wrapping_add(1);
    }
    if host.read_byte(receiver.wrapping_add(0x594))? != 0 {
        host.enable_recipient(owner, 0, 1, stack)?;
    }
    Ok(())
}

/// Control.dll RVA 0xebc0. `receiver` is four bytes after the primary owner
/// interface. `source` points to the caller's live 0x48-byte record.
///
/// # Errors
/// Propagates the first failed access or call after any preceding effects.
pub fn damage_ingress_ebc0<H: DamageIngressHost>(
    host: &mut H,
    receiver: u32,
    source: u32,
    stack: &mut X87Stack,
) -> Result<(), H::Error> {
    let source_id = host.read_word(source.wrapping_add(0x18))?;
    let scene = host.read_word(receiver.wrapping_add(0x18))?;
    host.notify_scene(scene, 0x10, 0x19, source_id, stack)?;
    reverse_shield(host, receiver, source, stack)?;

    let type_pointer = host.read_word(source)?;
    let kind = host.read_word(type_pointer)?;
    let owner = receiver.wrapping_sub(4);
    if kind == 2 {
        if host.read_word(source.wrapping_add(0x0c))? == 0
            || host.read_word(source.wrapping_add(0x10))? == u32::MAX - 1
            || host.read_word(source.wrapping_add(0x14))? == u32::MAX
        {
            let local = copy_record(host, source, type_pointer, kind)?;
            let result = absorb_shield_damage_ff00(host, owner, local, stack);
            host.close_record(local);
            return result;
        }
        if host.read_byte(receiver.wrapping_add(0x5ac))? != 0 {
            return Ok(());
        }
        let scene = host.read_word(receiver.wrapping_add(0x18))?;
        let id = host.scene_id(scene, stack)?;
        if id == host.read_word(source.wrapping_add(0x18))? {
            return Ok(());
        }
        let index = host.read_word(source.wrapping_add(0x10))?;
        host.prepare_recipient(owner, index, source, stack)?;
        let flag_address = |rows: u32| {
            rows.wrapping_add(index.wrapping_mul(0x2c))
                .wrapping_add(0x28)
        };
        let rows = host.read_word(receiver.wrapping_add(0x558))?;
        if host.read_byte(flag_address(rows))? & 0x10 != 0 {
            host.dispatch_recipient(owner, index, source, stack)?;
        }
        if host.read_byte(receiver.wrapping_add(0x594))? != 0 {
            let rows = host.read_word(receiver.wrapping_add(0x558))?;
            if host.read_byte(flag_address(rows))? & 0x40 != 0 {
                host.enable_recipient(owner, index, 1, stack)?;
            } else {
                host.reset_recipient(owner, index, 1, stack)?;
            }
        }
    } else if kind > 2 && kind <= 4 {
        let local = copy_record(host, source, type_pointer, kind)?;
        let result = (|| {
            absorb_shield_damage_ff00(host, owner, local, stack)?;
            stack.fld_m32(host.read_word(local.wrapping_add(0x34))?);
            if stack.fcomp_m32(0) & 0x4000 != 0 {
                return Ok(());
            }
            dispatch_area(host, receiver, source, local, stack)
        })();
        host.close_record(local);
        result?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
