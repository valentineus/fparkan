/// DirectInput and global memory calls made by `QueryJoy`.
pub trait QueryApi {
    fn create(&mut self, instance: u32, version: u32, out: &mut u32, outer: u32) -> u32;
    fn enumerate(
        &mut self,
        input: u32,
        kind: u32,
        context: u32,
        flags: u32,
        callback: &mut dyn FnMut(&[u32; 5]) -> u32,
    ) -> u32;
    /// GlobalAlloc. `memory` is the backing storage of the requested block;
    /// the adapter applies `GMEM_ZEROINIT` to it when the call succeeds.
    fn allocate<T: Copy + Default>(&mut self, flags: u32, size: u32, memory: &mut [T]) -> u32;
    fn lock(&mut self, handle: u32) -> u32;
    fn handle(&mut self, ptr: u32) -> u32;
    fn unlock(&mut self, handle: u32) -> u32;
    fn free(&mut self, handle: u32) -> u32;
    fn device(&mut self, input: u32, guid: &[u32; 4], out: &mut u32, outer: u32) -> u32;
    fn query(&mut self, device: u32, iid_rva: u32, out: &mut u32) -> u32;
    fn format(&mut self, device: u32, data_rva: u32) -> u32;
    fn caps(&mut self, device: u32, out: &mut [u32; 11]) -> u32;
    fn release(&mut self, object: u32) -> u32;
    /// Bytes in the block that the locked pointer `ptr` designates, as the
    /// heap records them; zero for a null or freed pointer. The original
    /// makes no such call: the ports consult it only to stop where a table
    /// read leaves its block and the original reads unrelated heap memory.
    fn block_size(&self, ptr: u32) -> u32;
}

/// Checks that entry `index` of `stride` bytes lies inside the block at
/// `table`. The original reads beyond the block without a check; the
/// result depends on the heap, so the port stops with an error naming the
/// reading instruction.
pub(super) fn check_entry(api: &impl QueryApi, table: u32, index: usize, stride: u32, rva: u32) {
    let end = (index as u64 + 1) * u64::from(stride);
    assert!(
        end <= u64::from(api.block_size(table)),
        "Joystick.dll RVA {rva:#x}: entry {index:#x} lies past the end of its block"
    );
}

/// The caller supplies backing storage for each of the three allocations.
pub struct QueryState<'a> {
    /// Joystick.dll words from RVA 0x6360, in address order.
    pub globals: &'a mut [u32; 10],
    pub guids: &'a mut [[u32; 4]],
    pub devices: &'a mut [u32],
    pub extended: &'a mut [u32],
}

/// Joystick.dll RVA 0x1000, QueryJoy.
///
/// `Err` carries the RVA of the read through a null table pointer in the
/// error tail at 0x133f. The tail reads the tables with the current count,
/// which can exceed the size `CreateJoy` allocated them with; such a read
/// stops with an error naming 0x135f or 0x137a. Writing more GUIDs in the
/// second enumeration than the first one counted overflows the original heap
/// block; here it stops with an explicit error naming RVA 0x1476.
pub fn query_joy(
    state: &mut QueryState<'_>,
    arg: &mut u32,
    caps: Option<&mut [u32; 11]>,
    api: &mut impl QueryApi,
) -> Result<u32, u32> {
    let globals = &mut *state.globals;
    let Some(caps) = caps else {
        globals[2] &= !0xff00;
        globals[0] = api.create(globals[1], 0x700, &mut globals[3], 0);
        if globals[0] != 0 {
            return Ok(0);
        }
        globals[0] = api.enumerate(globals[3], 4, 0, 1, &mut |instance| {
            super::enum_joy(&mut globals[2], instance, None)
        });
        api.release(globals[3]);
        globals[3] = 0;
        if globals[0] != 0 {
            return Ok(0);
        }
        *arg = (globals[2] >> 8) & 0xff;
        return Ok(1);
    };

    'failure: {
        globals[0] = api.create(globals[1], 0x700, &mut globals[3], 0);
        if globals[0] != 0 {
            break 'failure;
        }

        let count = ((globals[2] >> 8) & 0xff) as usize;
        let guids = state
            .guids
            .get_mut(..count)
            .expect("Joystick.dll RVA 0x10d2: GUID storage is shorter than the block");
        let handle = api.allocate(0x60, count as u32 * 16, guids.as_flattened_mut());
        globals[6] = api.lock(handle);
        if globals[6] == 0 {
            break 'failure;
        }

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
            .expect("Joystick.dll RVA 0x1122: device storage is shorter than the block");
        let handle = api.allocate(0x60, count as u32 * 4, devices);
        globals[4] = api.lock(handle);
        let extended = state
            .extended
            .get_mut(..count)
            .expect("Joystick.dll RVA 0x113a: interface storage is shorter than the block");
        let handle = api.allocate(0x60, count as u32 * 4, extended);
        globals[5] = api.lock(handle);
        if globals[4] == 0 || globals[5] == 0 {
            break 'failure;
        }

        for index in 0..count {
            globals[0] = api.device(
                globals[3],
                &state.guids[index],
                &mut state.devices[index],
                0,
            );
            if globals[0] != 0 {
                break 'failure;
            }
            globals[0] = api.query(state.devices[index], 0x51a0, &mut state.extended[index]);
            if globals[0] != 0 {
                break 'failure;
            }
            // 0x11e6 discards SetDataFormat's HRESULT; 0x11e9 checks QueryInterface's again.
            api.format(state.extended[index], 0x53a0);
            if globals[0] != 0 {
                break 'failure;
            }
            if index as u32 == *arg {
                caps.fill(0);
                caps[0] = 44;
                globals[0] = api.caps(state.extended[index], caps);
                if globals[0] != 0 {
                    break 'failure;
                }
                break;
            }
        }

        // Success tail at 0x124b. Both tables are known to be present.
        let count = ((globals[2] >> 8) & 0xff) as usize;
        for index in 0..count {
            if state.extended[index] != 0 {
                api.release(state.extended[index]);
                state.extended[index] = 0;
            }
            if state.devices[index] != 0 {
                api.release(state.devices[index]);
                state.devices[index] = 0;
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
            // The original keeps the freed GUID pointer at 0x6378 here.
        }
        return Ok(1);
    }

    // Error tail at 0x133f. The tables are read without a null check.
    let count = ((globals[2] >> 8) & 0xff) as usize;
    for index in 0..count {
        if globals[5] == 0 {
            return Err(0x135f);
        }
        check_entry(api, globals[5], index, 4, 0x135f);
        if state.extended[index] != 0 {
            api.release(state.extended[index]);
            state.extended[index] = 0;
        }
        if globals[4] == 0 {
            return Err(0x137a);
        }
        check_entry(api, globals[4], index, 4, 0x137a);
        if state.devices[index] != 0 {
            api.release(state.devices[index]);
            state.devices[index] = 0;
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
    Ok(0)
}
