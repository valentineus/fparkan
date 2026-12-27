//! Addressed operands for the Ngi32 SSE array routines.

/// One read or write represents one machine memory operand. A failed write
/// must leave the entire operand unchanged.
pub trait FastMemory {
    type Error;

    fn read(&mut self, address: u32, bytes: &mut [u8], rva: u32) -> Result<(), Self::Error>;
    fn read_aligned_16(
        &mut self,
        address: u32,
        bytes: &mut [u8; 16],
        rva: u32,
    ) -> Result<(), Self::Error>;
    fn check_write(&mut self, address: u32, len: usize, rva: u32) -> Result<(), Self::Error>;
    fn write(&mut self, address: u32, bytes: &[u8], rva: u32) -> Result<(), Self::Error>;
}

pub(super) struct SliceMemory<'a> {
    pub bytes: &'a mut [u8],
    pub entry: u32,
}

impl FastMemory for SliceMemory<'_> {
    type Error = std::convert::Infallible;

    fn read(&mut self, address: u32, bytes: &mut [u8], _: u32) -> Result<(), Self::Error> {
        bytes.copy_from_slice(super::bytes(self.bytes, address, bytes.len(), self.entry));
        Ok(())
    }

    fn read_aligned_16(
        &mut self,
        address: u32,
        bytes: &mut [u8; 16],
        _: u32,
    ) -> Result<(), Self::Error> {
        super::check_aligned(address, self.entry);
        self.read(address, bytes, self.entry)
    }

    fn write(&mut self, address: u32, bytes: &[u8], _: u32) -> Result<(), Self::Error> {
        super::bytes_mut(self.bytes, address, bytes.len(), self.entry).copy_from_slice(bytes);
        Ok(())
    }

    fn check_write(&mut self, address: u32, len: usize, _: u32) -> Result<(), Self::Error> {
        let _ = super::bytes_mut(self.bytes, address, len, self.entry);
        Ok(())
    }
}
