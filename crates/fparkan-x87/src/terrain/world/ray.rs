//! World ray traversal through scene and collision interfaces.

use crate::X87Stack;

/// Borrow the nine words used by the native hit record. The last four words
/// can remain unwritten by a provider.
pub struct RayHit<'a> {
    pub prefix: &'a mut [u32; 5],
    pub tail: &'a mut [Option<u32>; 4],
}

impl<'a> RayHit<'a> {
    pub fn new(prefix: &'a mut [u32; 5], tail: &'a mut [Option<u32>; 4]) -> Self {
        Self { prefix, tail }
    }

    pub(crate) fn word(&self, index: usize) -> Option<u32> {
        if index < 5 {
            Some(self.prefix[index])
        } else {
            self.tail[index - 5]
        }
    }

    pub(crate) fn set_word(&mut self, index: usize, value: u32) {
        if index < 5 {
            self.prefix[index] = value;
        } else {
            self.tail[index - 5] = Some(value);
        }
    }
}

/// The child-list output slot initially contains the scene pointer itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayChildren<S, C> {
    Scene(S),
    List(C),
    Null,
}

/// Calls through the world queue, scene, collision provider and child list.
/// Handles retain their native identity across recursive calls.
pub trait RayHost {
    type World: Copy;
    type Scene: Copy;
    type Provider: Copy;
    type Children: Copy;
    type Error;

    fn first_landscape_79d0(
        &mut self,
        world: Self::World,
        stack: &mut X87Stack,
    ) -> Result<Option<Self::Scene>, Self::Error>;
    fn scene_class(&mut self, scene: Self::Scene, stack: &mut X87Stack)
        -> Result<u32, Self::Error>;
    fn query_provider(
        &mut self,
        scene: Self::Scene,
        interface: u32,
        out: &mut Option<Self::Provider>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn trace_provider(
        &mut self,
        provider: Self::Provider,
        mode: u32,
        origin: &[u32; 3],
        filter: &[u32; 8],
        hit: &mut RayHit<'_>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    fn children(
        &mut self,
        scene: Self::Scene,
        from: &[u32; 3],
        to: &[u32; 3],
        zero: u32,
        out: &mut RayChildren<Self::Scene, Self::Children>,
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error>;
    /// Read from the current list, after any preceding recursive callbacks.
    fn child_at(
        &mut self,
        children: RayChildren<Self::Scene, Self::Children>,
        byte_offset: u32,
    ) -> Result<Self::Scene, Self::Error>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayWord {
    Candidate,
    Output,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RayError<E> {
    Host(E),
    /// The original table has 16 established class entries.
    ClassOutsideTable {
        rva: u32,
        class: u32,
    },
    MissingProvider {
        rva: u32,
    },
    MissingChildren {
        rva: u32,
    },
    UninitializedWord {
        rva: u32,
        record: RayWord,
        index: usize,
    },
}

fn candidate_word<E>(hit: &RayHit<'_>, index: usize, rva: u32) -> Result<u32, RayError<E>> {
    hit.word(index).ok_or(RayError::UninitializedWord {
        rva,
        record: RayWord::Candidate,
        index,
    })
}

/// Terrain.dll RVA 0x171d0. A missing landscape leaves the hit untouched.
pub fn cast_ray_171d0<H: RayHost>(
    host: &mut H,
    world: H::World,
    stack: &mut X87Stack,
    mode: u32,
    origin: &[u32; 3],
    filter: &[u32; 8],
    hit: &mut RayHit<'_>,
) -> Result<u32, RayError<H::Error>> {
    let scene = host
        .first_landscape_79d0(world, stack)
        .map_err(RayError::Host)?;
    let Some(scene) = scene else {
        return Ok(0);
    };
    hit.set_word(8, 0x7f7f_ffff);
    cast_ray_17210(host, world, scene, stack, mode, origin, filter, hit)
}

/// Terrain.dll RVA 0x17210. Traverse each child in the order returned by its
/// scene. The x87 C0 test also selects unordered comparisons.
#[allow(clippy::too_many_arguments)]
pub fn cast_ray_17210<H: RayHost>(
    host: &mut H,
    world: H::World,
    scene: H::Scene,
    stack: &mut X87Stack,
    mode: u32,
    origin: &[u32; 3],
    filter: &[u32; 8],
    hit: &mut RayHit<'_>,
) -> Result<u32, RayError<H::Error>> {
    let mut prefix = [0, 0xffff_fffe, u32::MAX, u32::MAX, u32::MAX];
    let mut tail = [None; 4];
    let mut candidate = RayHit::new(&mut prefix, &mut tail);
    let class = host.scene_class(scene, stack).map_err(RayError::Host)?;
    if class >= 16 {
        return Err(RayError::ClassOutsideTable {
            rva: 0x1724f,
            class,
        });
    }
    let mut found = 0;
    if filter[0] & (1 << class) != 0 {
        let mut provider = None;
        let query = host
            .query_provider(scene, 0x18, &mut provider, stack)
            .map_err(RayError::Host)?;
        if query != 0 {
            let provider = provider.ok_or(RayError::MissingProvider { rva: 0x1727a })?;
            let result = host
                .trace_provider(provider, mode, origin, filter, &mut candidate, stack)
                .map_err(RayError::Host)?;
            if result != 0 {
                let z = candidate.word(8).ok_or(RayError::UninitializedWord {
                    rva: 0x17292,
                    record: RayWord::Candidate,
                    index: 8,
                })?;
                stack.fld_m32(z);
                let best = hit.word(8).ok_or(RayError::UninitializedWord {
                    rva: 0x17296,
                    record: RayWord::Output,
                    index: 8,
                })?;
                let status = stack.fcomp_m32(best);
                if status & 0x0100 != 0 {
                    // Preserve the native load/store order and partial writes.
                    let [word0, word1, word2, word3, word4] = *candidate.prefix;
                    hit.set_word(0, word0);
                    hit.set_word(2, word2);
                    hit.set_word(1, word1);
                    hit.set_word(3, word3);
                    let word5 = candidate_word(&candidate, 5, 0x172c0)?;
                    hit.set_word(4, word4);
                    let word6 = candidate_word(&candidate, 6, 0x172ca)?;
                    found = 1;
                    hit.set_word(5, word5);
                    let word7 = candidate_word(&candidate, 7, 0x172d8)?;
                    hit.set_word(6, word6);
                    let word8 = candidate_word(&candidate, 8, 0x172df)?;
                    hit.set_word(8, word8);
                    hit.set_word(7, word7);
                }
            }
        }
    }
    let mut children = RayChildren::Scene(scene);
    let count = host
        .children(scene, origin, origin, 0, &mut children, stack)
        .map_err(RayError::Host)? as i32;
    if count > 0 {
        if matches!(children, RayChildren::Null) {
            return Err(RayError::MissingChildren { rva: 0x1730e });
        }
        for index in 0..count as u32 {
            let child = host
                .child_at(children, index.wrapping_mul(4))
                .map_err(RayError::Host)?;
            found |= cast_ray_17210(host, world, child, stack, mode, origin, filter, hit)?;
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
