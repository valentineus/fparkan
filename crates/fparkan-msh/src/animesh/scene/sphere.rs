//! Mesh bounding-sphere queries.

use crate::MshError;
use fparkan_x87::{ngi32::point::transform_23fc0, X87Stack};

fn missing(field: &'static str) -> MshError {
    MshError::InvalidGeometry(format!("AniMesh.dll RVA 0x14580: {field}"))
}

// The two accessors preserve the native read and write order for overlapping
// output. The typed form borrows the inputs. Mode 2 packs twelve root words
// and three coordinates for the existing Ngi entry.
trait SphereAccess {
    fn sphere_word(&self, index: usize) -> u32;
    fn root_word(&self, index: usize) -> u32;
    fn write_word(&mut self, index: usize, word: u32);
}

struct Typed<'a> {
    sphere: &'a [u32; 4],
    root: &'a [u32; 16],
    output: &'a mut [u32; 4],
}

impl SphereAccess for Typed<'_> {
    fn sphere_word(&self, index: usize) -> u32 {
        self.sphere[index]
    }

    fn root_word(&self, index: usize) -> u32 {
        self.root[index]
    }

    fn write_word(&mut self, index: usize, word: u32) {
        self.output[index] = word;
    }
}

struct Memory<'a> {
    bytes: &'a mut [u8],
    sphere: usize,
    root: usize,
    output: usize,
}

fn read(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

impl SphereAccess for Memory<'_> {
    fn sphere_word(&self, index: usize) -> u32 {
        read(self.bytes, self.sphere + 4 * index)
    }

    fn root_word(&self, index: usize) -> u32 {
        read(self.bytes, self.root + 4 * index)
    }

    fn write_word(&mut self, index: usize, word: u32) {
        let at = self.output + 4 * index;
        self.bytes[at..at + 4].copy_from_slice(&word.to_le_bytes());
    }
}

// AniMesh.dll RVA 0x14580. The return register contains the last radius
// load. Mode 2 snapshots all four source words before transforming XYZ.
fn query(access: &mut impl SphereAccess, mode: u32, stack: &mut X87Stack) -> u32 {
    if mode == 2 {
        // Ngi32.dll RVA 0x23fc0 takes a matrix and an in-place point in one
        // byte view. The native caller already uses a temporary point.
        let mut memory = [0u8; 60];
        let mut point = [0; 4];
        point[3] = access.sphere_word(3);
        for (i, word) in point[..3].iter_mut().enumerate() {
            *word = access.sphere_word(i);
        }
        for i in 0..12 {
            memory[4 * i..4 * i + 4].copy_from_slice(&access.root_word(i).to_le_bytes());
        }
        for i in 0..3 {
            memory[48 + 4 * i..52 + 4 * i].copy_from_slice(&point[i].to_le_bytes());
        }
        transform_23fc0(&mut memory, 0, 48, stack);
        for i in 0..3 {
            point[i] = read(&memory, 48 + 4 * i);
        }
        for (i, word) in point.into_iter().enumerate() {
            access.write_word(i, word);
        }
        point[3]
    } else {
        let mut eax = 0;
        for i in 0..4 {
            eax = access.sphere_word(i);
            access.write_word(i, eax);
        }
        eax
    }
}

/// AniMesh.dll RVA 0x14580. Query the live mesh sphere and return native EAX.
///
/// Mode 2 transforms the center by the live root matrix and leaves the radius
/// bits untouched. All other modes copy the four words in order.
#[must_use]
pub fn mesh_sphere_14580(
    sphere: &[u32; 4],
    root_world: &[u32; 16],
    mode: u32,
    output: &mut [u32; 4],
    stack: &mut X87Stack,
) -> u32 {
    query(
        &mut Typed {
            sphere,
            root: root_world,
            output,
        },
        mode,
        stack,
    )
}

/// The same query on an aliased byte backing. Offsets may be unaligned and
/// overlap. Only mode 2 reads the root matrix.
///
/// # Errors
/// Returns an error with the native RVA if any accessed range is outside
/// `memory`. Validation precedes writes.
pub fn mesh_sphere_in_memory_14580(
    memory: &mut [u8],
    sphere: u32,
    root_world: u32,
    mode: u32,
    output: u32,
    stack: &mut X87Stack,
) -> Result<u32, MshError> {
    let range = |offset: u32, length: usize, field| {
        let offset = offset as usize;
        memory
            .get(offset..)
            .and_then(|tail| tail.get(..length))
            .map(|_| offset)
            .ok_or_else(|| missing(field))
    };
    let sphere = range(sphere, 16, "sphere")?;
    let output = range(output, 16, "output")?;
    let root = if mode == 2 {
        range(root_world, 48, "root matrix")?
    } else {
        0
    };
    Ok(query(
        &mut Memory {
            bytes: memory,
            sphere,
            root,
            output,
        },
        mode,
        stack,
    ))
}

#[cfg(test)]
mod tests;
