//! Joystick.dll CreateJoy and ReleaseJoy.

use super::query::{check_entry, QueryApi};

/// The one DirectInput call of `CreateJoy` that `QueryJoy` does not make.
pub trait DeviceApi: QueryApi {
    /// IDirectInputDevice7A::SetCooperativeLevel, vtable slot +0x34.
    fn cooperate(&mut self, device: u32, window: u32, flags: u32) -> u32;
}

/// The caller supplies backing storage for each of the six allocations.
/// A non-null table word at RVA 0x6370..0x6384 designates this storage;
/// `QueryApi::block_size` tells how much of it the block covers.
pub struct DeviceState<'a> {
    /// Joystick.dll words from RVA 0x6360, in address order.
    pub globals: &'a mut [u32; 10],
    /// RVA 0x6378, 16 bytes per device.
    pub guids: &'a mut [[u32; 4]],
    /// RVA 0x6370, IDirectInputDevice per device.
    pub devices: &'a mut [u32],
    /// RVA 0x6374, IDirectInputDevice7A per device (IID at RVA 0x51a0).
    pub extended: &'a mut [u32],
    /// RVA 0x6384, 44 bytes per device.
    pub caps: &'a mut [[u32; 11]],
    /// RVA 0x637c, 80 bytes per device.
    pub current: &'a mut [u8],
    /// RVA 0x6380, 80 bytes per device.
    pub previous: &'a mut [u8],
}

/// The slot that `index` addresses in the table at `table` with entries of
/// `stride` bytes. Both functions scale the index in 32-bit arithmetic:
/// `[table + esi*4]`, `shl esi, 4` and `lea`/`lea`/`shl` for 44 bytes. Every
/// product wraps modulo 2^32, so all three offsets name slot `index mod 2^30`.
/// A null table or a slot past the end of the block stops with an error
/// naming the first instruction that uses the address. The block size, not
/// the count at 0x6369, decides: `QueryJoy` recounts devices without
/// reallocating the tables of `CreateJoy`.
fn table_slot(api: &impl QueryApi, table: u32, index: u32, stride: u32, rva: u32) -> usize {
    let slot = (index & 0x3fff_ffff) as usize;
    assert!(table != 0, "Joystick.dll RVA {rva:#x}: the table is null");
    check_entry(api, table, slot, stride, rva);
    slot
}

/// Joystick.dll RVA 0x14a0, CreateJoy.
///
/// The byte at 0x6368 counts open devices. At zero the function creates
/// DirectInput and all six tables; otherwise it reuses them.
///
/// `Err` carries the RVA of a read through a null pointer: the device tables
/// in the failure tail at 0x16af and the DirectInput interface at 0x181c.
/// A negative index passes the signed check at 0x14ae. The tables are
/// addressed as `index * 4`, `index << 4` and `index * 44` in 32-bit
/// arithmetic, so an index equal to slot k modulo 2^30 (0x80000000 + k,
/// 0xc0000000 + k) addresses slot k itself. Any other negative index, and a
/// slot past a block allocated for fewer devices than 0x6369 now counts,
/// addresses memory outside the tables; here it stops with an explicit error.
///
/// The increment at 0x1953 is unchecked as well: 256 successful opens take
/// the byte from 255 to 0 with the tables allocated, and the next call
/// takes the first-open path again.
pub fn create_joy(
    state: &mut DeviceState<'_>,
    window: u32,
    index: u32,
    api: &mut impl DeviceApi,
) -> Result<u32, u32> {
    let globals = &mut *state.globals;
    let count = (globals[2] >> 8) & 0xff;
    if index as i32 >= count as i32 {
        return Ok(0);
    }

    'opened: {
        if globals[2] & 0xff != 0 {
            // 0x1807. Neither DirectInput nor the tables are checked.
            if globals[3] == 0 {
                return Err(0x181c);
            }
            let i = table_slot(api, globals[6], index, 16, 0x1828);
            table_slot(api, globals[4], index, 4, 0x1828);
            globals[0] = api.device(globals[3], &state.guids[i], &mut state.devices[i], 0);
            if globals[0] != 0 {
                state.devices[i] = 0;
                return Ok(0);
            }
            table_slot(api, globals[5], index, 4, 0x1860);
            globals[0] = api.query(state.devices[i], 0x51a0, &mut state.extended[i]);
            if globals[0] != 0 {
                api.release(state.devices[i]);
                state.devices[i] = 0;
                state.extended[i] = 0;
                return Ok(0);
            }
            'failure: {
                globals[0] = api.cooperate(state.extended[i], window, 5);
                if globals[0] != 0 {
                    break 'failure;
                }
                // 0x18c3 discards SetDataFormat's HRESULT; 0x18c6 checks
                // SetCooperativeLevel's again.
                api.format(state.extended[i], 0x53a0);
                if globals[0] != 0 {
                    break 'failure;
                }
                table_slot(api, globals[9], index, 44, 0x18e6);
                let caps = &mut state.caps[i];
                caps.fill(0);
                caps[0] = 44;
                globals[0] = api.caps(state.extended[i], caps);
                if globals[0] == 0 {
                    break 'opened;
                }
            }
            // 0x1915 releases the first interface before the second.
            api.release(state.devices[i]);
            state.devices[i] = 0;
            api.release(state.extended[i]);
            state.extended[i] = 0;
            return Ok(0);
        }

        'failure: {
            globals[0] = api.create(globals[1], 0x700, &mut globals[3], 0);
            if globals[0] != 0 {
                break 'failure;
            }

            let count = ((globals[2] >> 8) & 0xff) as usize;
            let guids = state
                .guids
                .get_mut(..count)
                .expect("Joystick.dll RVA 0x14fe: GUID storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 16, guids.as_flattened_mut());
            globals[6] = api.lock(handle);
            if globals[6] == 0 {
                break 'failure;
            }

            let count = ((globals[2] >> 8) & 0xff) as usize;
            let caps = state
                .caps
                .get_mut(..count)
                .expect("Joystick.dll RVA 0x1529: capability storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 44, caps.as_flattened_mut());
            globals[9] = api.lock(handle);
            if globals[9] == 0 {
                break 'failure;
            }

            let count = ((globals[2] >> 8) & 0xff) as usize;
            let current = state
                .current
                .get_mut(..count * 80)
                .expect("Joystick.dll RVA 0x154b: state storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 80, current);
            globals[7] = api.lock(handle);
            let count = ((globals[2] >> 8) & 0xff) as usize;
            let previous = state
                .previous
                .get_mut(..count * 80)
                .expect("Joystick.dll RVA 0x1565: state storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 80, previous);
            globals[8] = api.lock(handle);
            if globals[7] == 0 || globals[8] == 0 {
                break 'failure;
            }

            // The byte at 0x6368 is zero on this path, so the GUIDs start at slot 0.
            globals[0] = api.enumerate(globals[3], 4, globals[6], 1, &mut |instance| {
                super::enum_joy(&mut globals[2], instance, Some(&mut *guids))
            });
            globals[2] &= !0xff;
            if globals[0] != 0 {
                break 'failure;
            }

            let count = ((globals[2] >> 8) & 0xff) as usize;
            let devices = state
                .devices
                .get_mut(..count)
                .expect("Joystick.dll RVA 0x15c1: device storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 4, devices);
            globals[4] = api.lock(handle);
            let count = ((globals[2] >> 8) & 0xff) as usize;
            let extended = state
                .extended
                .get_mut(..count)
                .expect("Joystick.dll RVA 0x15d8: interface storage is shorter than the block");
            let handle = api.allocate(0x60, count as u32 * 4, extended);
            globals[5] = api.lock(handle);
            if globals[4] == 0 || globals[5] == 0 {
                break 'failure;
            }

            let i = table_slot(api, globals[6], index, 16, 0x1613);
            table_slot(api, globals[4], index, 4, 0x1613);
            globals[0] = api.device(globals[3], &state.guids[i], &mut state.devices[i], 0);
            if globals[0] != 0 {
                break 'failure;
            }
            table_slot(api, globals[5], index, 4, 0x163e);
            globals[0] = api.query(state.devices[i], 0x51a0, &mut state.extended[i]);
            if globals[0] != 0 {
                break 'failure;
            }
            // 0x1659 discards SetDataFormat's HRESULT; 0x165c checks
            // QueryInterface's again. This path never sets the cooperative level.
            api.format(state.extended[i], 0x53a0);
            if globals[0] != 0 {
                break 'failure;
            }
            table_slot(api, globals[9], index, 44, 0x167c);
            let caps = &mut state.caps[i];
            caps.fill(0);
            caps[0] = 44;
            globals[0] = api.caps(state.extended[i], caps);
            if globals[0] == 0 {
                break 'opened;
            }
        }

        // Failure tail at 0x16af. The tables are read without a null check.
        let count = ((globals[2] >> 8) & 0xff) as usize;
        for i in 0..count {
            if globals[5] == 0 {
                return Err(0x16cf);
            }
            check_entry(api, globals[5], i, 4, 0x16cf);
            if state.extended[i] != 0 {
                api.release(state.extended[i]);
                state.extended[i] = 0;
            }
            if globals[4] == 0 {
                return Err(0x16ea);
            }
            check_entry(api, globals[4], i, 4, 0x16ea);
            if state.devices[i] != 0 {
                api.release(state.devices[i]);
                state.devices[i] = 0;
            }
        }
        if globals[4] != 0 {
            let handle = api.handle(globals[4]);
            api.unlock(handle);
            let handle = api.handle(globals[4]);
            api.free(handle);
            globals[4] = 0;
        }
        if globals[5] != 0 {
            let handle = api.handle(globals[5]);
            api.unlock(handle);
            let handle = api.handle(globals[5]);
            api.free(handle);
            globals[5] = 0;
        }
        if globals[3] != 0 {
            api.release(globals[3]);
            globals[3] = 0;
        }
        if globals[6] != 0 {
            let handle = api.handle(globals[6]);
            api.unlock(handle);
            let handle = api.handle(globals[6]);
            api.free(handle);
            globals[6] = 0;
        }
        if globals[9] != 0 {
            let handle = api.handle(globals[9]);
            api.unlock(handle);
            let handle = api.handle(globals[9]);
            api.free(handle);
            globals[9] = 0;
        }
        if globals[7] != 0 {
            let handle = api.handle(globals[7]);
            api.unlock(handle);
            let handle = api.handle(globals[7]);
            api.free(handle);
            globals[7] = 0;
        }
        if globals[8] != 0 {
            let handle = api.handle(globals[8]);
            api.unlock(handle);
            let handle = api.handle(globals[8]);
            api.free(handle);
            globals[8] = 0;
        }
        return Ok(0);
    }

    // 0x194d.
    globals[2] = (globals[2] & !0xff) | (globals[2].wrapping_add(1) & 0xff);
    Ok(1)
}

/// Joystick.dll RVA 0x1970, ReleaseJoy.
///
/// The export is declared without a result, and World3D ignores EAX. `Ok`
/// carries EAX at `ret 4` all the same, so the oracle can compare it: the
/// zero-extended device count after the range check at 0x197e; after a
/// decrement to a nonzero value the new byte 0x6368 in AL over the upper
/// bytes of the device `Release` result at 0x19b4 (zero when the device
/// entry was null); after the full release the `GlobalFree` result for
/// 0x6380, or zero when that pointer was null.
///
/// The byte at 0x6368 is decremented without a check. It is zero with the
/// interface table allocated only after the unchecked increment in
/// `create_joy` wrapped it from 255; then it wraps back to 255 here and the
/// tables stay allocated. In every other state with a zero byte the table
/// at 0x6374 is null and the read at 0x198f faults first. `Err` carries the
/// RVA of a read through a null table pointer. A negative index passes the
/// signed check and addresses slot `index mod 2^30` as in `create_joy`.
pub fn release_joy(
    state: &mut DeviceState<'_>,
    index: u32,
    api: &mut impl QueryApi,
) -> Result<u32, u32> {
    let globals = &mut *state.globals;
    let count = (globals[2] >> 8) & 0xff;
    if index as i32 >= count as i32 {
        return Ok(count);
    }
    if globals[5] == 0 {
        return Err(0x198f);
    }
    let i = table_slot(api, globals[5], index, 4, 0x198f);
    if state.extended[i] != 0 {
        api.release(state.extended[i]);
        state.extended[i] = 0;
    }
    if globals[4] == 0 {
        return Err(0x19aa);
    }
    table_slot(api, globals[4], index, 4, 0x19aa);
    let mut eax = 0;
    if state.devices[i] != 0 {
        eax = api.release(state.devices[i]);
        state.devices[i] = 0;
    }

    let open = (globals[2] as u8).wrapping_sub(1);
    globals[2] = (globals[2] & !0xff) | u32::from(open);
    if open != 0 {
        return Ok((eax & !0xff) | u32::from(open));
    }
    if globals[4] != 0 {
        let handle = api.handle(globals[4]);
        api.unlock(handle);
        let handle = api.handle(globals[4]);
        api.free(handle);
        globals[4] = 0;
    }
    if globals[5] != 0 {
        let handle = api.handle(globals[5]);
        api.unlock(handle);
        let handle = api.handle(globals[5]);
        api.free(handle);
        globals[5] = 0;
    }
    if globals[3] != 0 {
        api.release(globals[3]);
        globals[3] = 0;
    }
    if globals[6] != 0 {
        let handle = api.handle(globals[6]);
        api.unlock(handle);
        let handle = api.handle(globals[6]);
        api.free(handle);
        globals[6] = 0;
    }
    if globals[9] != 0 {
        let handle = api.handle(globals[9]);
        api.unlock(handle);
        let handle = api.handle(globals[9]);
        api.free(handle);
        globals[9] = 0;
    }
    if globals[7] != 0 {
        let handle = api.handle(globals[7]);
        api.unlock(handle);
        let handle = api.handle(globals[7]);
        api.free(handle);
        globals[7] = 0;
    }
    let mut eax = 0;
    if globals[8] != 0 {
        let handle = api.handle(globals[8]);
        api.unlock(handle);
        let handle = api.handle(globals[8]);
        eax = api.free(handle);
        globals[8] = 0;
    }
    Ok(eax)
}
