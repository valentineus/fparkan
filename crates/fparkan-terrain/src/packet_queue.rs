//! Sorted layer packets of Terrain.dll, common to the two layer vtables.

use fparkan_x87::{Real, X87Stack};

/// Terrain.dll, CShade fields +0x1724..+0x172f.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EffectLayer {
    pub table: u32,
    pub row: u32,
    pub test_off: u32,
}

impl EffectLayer {
    /// Terrain.dll RVA 0x28280 (vtable 0x65108, slot +0x20).
    pub fn select_28280(&mut self, selector: u32) -> u32 {
        self.table = 1;
        let row = 6 + u32::from(selector != 0);
        self.row = row;
        self.test_off = (self.test_off & 0xffffff00) | u32::from(selector == 1);
        row
    }
}

/// Terrain.dll, packet fields +0x190 and +0x198.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketCounts {
    pub vertices: u32,
    pub indices: u32,
}

impl PacketCounts {
    /// Terrain.dll RVA 0x24c60 (vtable 0x64e48, slot +8).
    pub fn index_count_24c60(&self) -> u32 {
        self.indices
    }

    /// Terrain.dll RVA 0x24c70 (vtable 0x64e48, slot +0xc).
    pub fn vertex_count_24c70(&self) -> u32 {
        self.vertices
    }

    /// Terrain.dll RVA 0x1eb70, dispatches a nonempty packet to layer slot 0.
    pub fn dispatch_1eb70<T>(
        &self,
        table: u32,
        row: u32,
        world: &mut [T],
        scene: &mut [T],
        submit: impl FnOnce(&mut T) -> Result<u32, &'static str>,
    ) -> Result<u32, &'static str> {
        if self.index_count_24c60() == 0 {
            return Ok(0);
        }
        if self.vertex_count_24c70() == 0 {
            return Ok(0);
        }
        let layer = if table == 0 {
            world
                .get_mut(row as usize)
                .ok_or("Terrain.dll RVA 0x1eb70: world layer row outside table")?
        } else {
            scene
                .get_mut(row as usize)
                .ok_or("Terrain.dll RVA 0x1eb70: scene layer row outside table")?
        };
        submit(layer)
    }
}

/// Terrain.dll, fields of a sorted layer starting at +0xb8.
#[derive(Debug)]
pub struct SortedPackets {
    pairs: Vec<[u32; 2]>,
    count: u32,
    capacity: u32,
}

fn reserve(bytes: u32) -> Option<Vec<[u32; 2]>> {
    if bytes > 0xffffffe0 {
        return None;
    }
    let pairs = (bytes / 8) as usize;
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(pairs).ok()?;
    buffer.resize(pairs, [0; 2]);
    Some(buffer)
}

/// Terrain.dll RVA 0x1f8b0, sorted packet array pointer, count and capacity.
pub fn init_1f8b0<T>(allocate: impl FnOnce(u32) -> T) -> (T, u32, u32) {
    (allocate(0x1f40), 0, 1000)
}

impl SortedPackets {
    /// Terrain.dll RVA 0x1f8b0. Constructs the array at layer +0xb8.
    pub fn new_1f8b0() -> Self {
        Self::new_1f8b0_with(reserve)
    }

    // Terrain.dll RVA 0x1f8b0, with the allocation supplied by the caller.
    fn new_1f8b0_with(allocate: impl FnOnce(u32) -> Option<Vec<[u32; 2]>>) -> Self {
        let (pairs, count, capacity) = init_1f8b0(allocate);
        Self {
            pairs: pairs.unwrap_or_default(),
            count,
            capacity,
        }
    }

    /// Terrain.dll RVA 0x1e470, reads +0xbc.
    pub fn count_1e470(&self) -> u32 {
        self.count
    }

    /// Terrain.dll RVA 0x1e4a0, writes only +0xbc.
    pub fn clear_1e4a0(&mut self) {
        self.count = 0;
    }

    /// The occupied prefix of the array at layer +0xb8.
    pub fn entries(&self) -> &[[u32; 2]] {
        self.pairs
            .get(..self.count as usize)
            .expect("Terrain.dll RVA 0x1e470: count exceeds packet array")
    }

    // Terrain.dll RVA 0x26d50, inserts a pair and returns the new count.
    fn insert_26d50(&mut self, position: u32, pair: [u32; 2]) -> Result<u32, &'static str> {
        self.insert_26d50_with(position, pair, reserve)
    }

    // Terrain.dll RVA 0x26d50, with the allocations supplied by the caller.
    fn insert_26d50_with(
        &mut self,
        position: u32,
        pair: [u32; 2],
        mut allocate: impl FnMut(u32) -> Option<Vec<[u32; 2]>>,
    ) -> Result<u32, &'static str> {
        if position > self.count || self.count > self.capacity {
            return Err("Terrain.dll RVA 0x26d50: invalid insertion position or count");
        }
        if self.pairs.is_empty() {
            self.pairs = allocate(0x1f40).unwrap_or_default();
        }
        if self.count == self.capacity {
            let source = self
                .pairs
                .get(..self.capacity as usize)
                .ok_or("Terrain.dll RVA 0x26d50 (0x26da5): invalid source for array growth")?;
            let bytes = self.capacity.wrapping_mul(8).wrapping_add(0x320);
            let mut grown = allocate(bytes)
                .ok_or("Terrain.dll RVA 0x26d50 (0x26da5): copy into NULL on array growth")?;
            let target = grown
                .get_mut(..self.capacity as usize)
                .ok_or("Terrain.dll RVA 0x26d50 (0x26da5): invalid destination for array growth")?;
            target.copy_from_slice(source);
            self.pairs = grown;
            self.capacity = self.capacity.wrapping_add(100);
        }
        let position = position as usize;
        let count = self.count as usize;
        if self.pairs.is_empty() {
            return Err("Terrain.dll RVA 0x26d50 (0x26df9): packet write into NULL");
        }
        if count >= self.pairs.len() {
            return Err("Terrain.dll RVA 0x26d50 (0x26df9): packet write outside array");
        }
        if position != count {
            self.pairs.copy_within(position..count, position + 1);
        }
        self.pairs[position] = pair;
        self.count = self.count.wrapping_add(1);
        Ok(self.count)
    }

    /// Terrain.dll RVA 0x25b40, submit with the packet's distance callback.
    pub fn submit_25b40(
        &mut self,
        packet: u32,
        alpha: u32,
        distance: impl FnOnce() -> Real,
    ) -> Result<u8, &'static str> {
        let mut stack = X87Stack::EMPTY;
        self.submit_25b40_stack(&mut stack, packet, alpha, |stack| {
            stack.fld_m80(distance());
        })
    }

    /// Terrain.dll RVA 0x25b40..0x25c0b, submit on the caller's x87 stack.
    pub fn submit_25b40_stack(
        &mut self,
        stack: &mut X87Stack,
        packet: u32,
        alpha: u32,
        distance: impl FnOnce(&mut X87Stack),
    ) -> Result<u8, &'static str> {
        stack.fld_m32(alpha);
        if stack.fcomp_m32(0) & 0x4000 != 0 {
            return Ok(0);
        }
        distance(stack);
        let mut lo = 0u32;
        if self.count != 0 {
            let entries = self
                .pairs
                .get(..self.count as usize)
                .ok_or("Terrain.dll RVA 0x25b40: count exceeds packet array")?;
            let mut hi = self.count.wrapping_sub(1);
            while hi.wrapping_sub(lo) as i32 > 0 {
                let mid = ((hi.wrapping_add(lo) as i32) >> 1) as u32;
                let existing = entries
                    .get(mid as usize)
                    .ok_or("Terrain.dll RVA 0x25b40: invalid packet key index")?[1];
                stack.fld_st(0);
                stack.fsub_m32(existing);
                if stack.fcom_m32(0) & 0x4000 != 0 {
                    stack.fstp_st0();
                    lo = mid;
                    break;
                }
                if stack.fcomp_m32(0) & 0x0100 != 0 {
                    lo = mid.wrapping_add(1);
                } else {
                    hi = mid.wrapping_sub(1);
                }
            }
            if hi == lo {
                let existing = entries
                    .get(lo as usize)
                    .ok_or("Terrain.dll RVA 0x25b40: invalid final packet key index")?[1];
                if stack.fcom_m32(existing) & 0x0100 != 0 {
                    lo = lo.wrapping_add(1);
                }
            }
        }
        self.insert_26d50(lo, [packet, stack.fstp_m32()])?;
        Ok(0)
    }
}

#[cfg(test)]
mod dispatch_tests;
#[cfg(test)]
mod stack_tests;
#[cfg(test)]
mod tests;
