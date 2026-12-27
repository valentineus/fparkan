use super::super::memory::FastMemory;
use super::*;

struct Memory {
    bytes: [u8; 128],
    fail_write: Option<u32>,
}

impl FastMemory for Memory {
    type Error = (u32, u32);

    fn read(&mut self, address: u32, bytes: &mut [u8], rva: u32) -> Result<(), Self::Error> {
        let source = self
            .bytes
            .get(address as usize..address as usize + bytes.len())
            .ok_or((rva, address))?;
        bytes.copy_from_slice(source);
        Ok(())
    }

    fn read_aligned_16(
        &mut self,
        address: u32,
        bytes: &mut [u8; 16],
        rva: u32,
    ) -> Result<(), Self::Error> {
        if address & 15 != 0 {
            return Err((rva, address));
        }
        self.read(address, bytes, rva)
    }

    fn check_write(&mut self, address: u32, len: usize, rva: u32) -> Result<(), Self::Error> {
        if self
            .fail_write
            .is_some_and(|at| at >= address && (at - address) < len as u32)
            || self
                .bytes
                .get(address as usize..address as usize + len)
                .is_none()
        {
            return Err((rva, address));
        }
        Ok(())
    }

    fn write(&mut self, address: u32, bytes: &[u8], rva: u32) -> Result<(), Self::Error> {
        self.check_write(address, bytes.len(), rva)?;
        self.bytes[address as usize..address as usize + bytes.len()].copy_from_slice(bytes);
        Ok(())
    }
}

fn put(memory: &mut Memory, address: usize, words: &[f32]) {
    for (i, value) in words.iter().enumerate() {
        memory.bytes[address + i * 4..address + i * 4 + 4]
            .copy_from_slice(&value.to_bits().to_le_bytes());
    }
}

fn word(memory: &Memory, address: usize) -> u32 {
    u32::from_le_bytes(memory.bytes[address..address + 4].try_into().unwrap())
}

fn fixture() -> Memory {
    let mut memory = Memory {
        bytes: [0; 128],
        fail_write: None,
    };
    put(
        &mut memory,
        0,
        &[2.0, 0.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0],
    );
    put(&mut memory, 64, &[1.0, 2.0, 3.0]);
    put(&mut memory, 80, &[2.0, 3.0, 4.0]);
    memory
}

#[test]
fn rotate_and_scale_use_the_live_point_and_scale() {
    let mut memory = fixture();
    let mut mxcsr = 0x1f80;
    rotate_1ca00_in(&mut memory, 0, 64, &mut mxcsr).unwrap();
    assert_eq!(
        [word(&memory, 64), word(&memory, 68), word(&memory, 72)],
        [2.0_f32, 6.0, 12.0].map(f32::to_bits)
    );
    rotate_scale_1cad0_in(&mut memory, 0, 80, 64, &mut mxcsr).unwrap();
    assert_eq!(
        [word(&memory, 64), word(&memory, 68), word(&memory, 72)],
        [8.0_f32, 54.0, 192.0].map(f32::to_bits)
    );
    assert_eq!(
        [word(&memory, 80), word(&memory, 84), word(&memory, 88)],
        [2.0_f32, 3.0, 4.0].map(f32::to_bits)
    );
}

#[test]
fn instruction_faults_preserve_prior_stores_and_report_the_instruction() {
    let mut memory = fixture();
    let mut mxcsr = 0x1f80;
    assert_eq!(
        rotate_1ca00_in(&mut memory, 4, 64, &mut mxcsr),
        Err((0x1ca08, 4))
    );
    memory.fail_write = Some(72);
    assert_eq!(
        rotate_1ca00_in(&mut memory, 0, 64, &mut mxcsr),
        Err((0x1ca37, 72))
    );
    assert_eq!(
        [word(&memory, 64), word(&memory, 68), word(&memory, 72)],
        [2.0_f32, 6.0, 3.0].map(f32::to_bits)
    );
    assert_eq!(
        normalize_1d6f0_in(&mut memory, 64, &mut mxcsr),
        Err((0x1d747, 72))
    );
}
