use crate::MshError;

/// AniMesh.dll, model vtable RVA 0x2057c, fields +0x1c8..+0x1d0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ModelCameras {
    cameras: Vec<u32>,
    count: u32,
    capacity: u32,
}

// AniMesh.dll RVA 0x5ec0 and 0x5fa0, CRT allocation via 0x19466,
// 0x198b2, 0x198de and 0x19934..0x1994a (HeapAlloc size in bytes).
fn reserve(words: u32) -> Option<Vec<u32>> {
    let bytes = words.wrapping_mul(4);
    if bytes > 0xffffffe0 {
        return None;
    }
    let physical_words = ((bytes.max(1).wrapping_add(15) & !15) / 4) as usize;
    let mut cameras = Vec::new();
    cameras.try_reserve_exact(physical_words).ok()?;
    cameras.resize(physical_words, 0);
    Some(cameras)
}

impl ModelCameras {
    /// AniMesh.dll, model +0x1cc (RVA 0x5ec0, 0x5f60, 0x5fa0).
    pub fn count(&self) -> u32 {
        self.count
    }

    /// AniMesh.dll, model +0x1d0 (RVA 0x5ec0, 0x5fa0).
    pub fn capacity(&self) -> u32 {
        self.capacity
    }

    /// AniMesh.dll RVA 0x5ec0, adds a camera and returns its old count in EAX.
    pub fn add_camera_5ec0(&mut self, camera: u32) -> Result<u32, MshError> {
        self.add_camera_5ec0_with(camera, reserve)
    }

    // AniMesh.dll RVA 0x5ec0, with the allocation answer supplied by the caller.
    fn add_camera_5ec0_with(
        &mut self,
        camera: u32,
        reserve: impl FnOnce(u32) -> Option<Vec<u32>>,
    ) -> Result<u32, MshError> {
        let old = self.count;
        let next = old.wrapping_add(1);
        let want = next.wrapping_add(1);
        if want > self.capacity {
            if let Some(mut cameras) = reserve(want) {
                if old != 0 {
                    let source = self.cameras.get(..old as usize).ok_or_else(|| {
                        MshError::InvalidGeometry(
                            "AniMesh.dll RVA 0x5ec0: camera array read".into(),
                        )
                    })?;
                    let target = cameras.get_mut(..old as usize).ok_or_else(|| {
                        MshError::InvalidGeometry(
                            "AniMesh.dll RVA 0x5ec0: camera array copy".into(),
                        )
                    })?;
                    target.copy_from_slice(source);
                }
                self.cameras = cameras;
                self.capacity = want;
            }
        }
        self.count = next;
        let cell = self.cameras.get_mut(old as usize).ok_or_else(|| {
            MshError::InvalidGeometry("AniMesh.dll RVA 0x5ec0: camera array write".into())
        })?;
        *cell = camera;
        Ok(old)
    }

    /// AniMesh.dll RVA 0x5f60. Only AL is changed after the search.
    pub fn has_camera_5f60(&self, camera: u32) -> u32 {
        let mut eax = 0u32;
        while eax < self.count {
            let value = self
                .cameras
                .get(eax as usize)
                .expect("AniMesh.dll RVA 0x5f60: camera array read");
            if *value == camera {
                break;
            }
            eax = eax.wrapping_add(1);
        }
        if eax == self.count {
            eax = u32::MAX;
        }
        (eax & 0xffffff00) | u32::from(eax != u32::MAX)
    }

    /// AniMesh.dll RVA 0x5fa0, removes the first matching camera.
    pub fn remove_camera_5fa0(&mut self, camera: u32) -> Result<u32, MshError> {
        self.remove_camera_5fa0_with(camera, reserve)
    }

    // AniMesh.dll RVA 0x5fa0, with the allocation answer supplied by the caller.
    fn remove_camera_5fa0_with(
        &mut self,
        camera: u32,
        reserve: impl FnOnce(u32) -> Option<Vec<u32>>,
    ) -> Result<u32, MshError> {
        let old = self.count;
        if old == 0 {
            return Ok(0);
        }
        let mut i = 0;
        while i < old {
            let value = self.cameras.get(i as usize).ok_or_else(|| {
                MshError::InvalidGeometry("AniMesh.dll RVA 0x5fa0: camera array read".into())
            })?;
            if *value == camera {
                break;
            }
            i = i.wrapping_add(1);
        }
        if i == old {
            return Ok(old);
        }
        if i.wrapping_add(1) < old {
            if self.cameras.len() < old as usize {
                return Err(MshError::InvalidGeometry(
                    "AniMesh.dll RVA 0x5fa0: camera array move".into(),
                ));
            }
            self.cameras
                .copy_within(i.wrapping_add(1) as usize..old as usize, i as usize);
        }
        let next = old.wrapping_sub(1);
        let want = next.wrapping_add(1);
        let mut eax = want;
        if want > self.capacity {
            if let Some(mut cameras) = reserve(want) {
                let source = self.cameras.get(..old as usize).ok_or_else(|| {
                    MshError::InvalidGeometry("AniMesh.dll RVA 0x5fa0: camera array read".into())
                })?;
                let target = cameras.get_mut(..old as usize).ok_or_else(|| {
                    MshError::InvalidGeometry("AniMesh.dll RVA 0x5fa0: camera array copy".into())
                })?;
                target.copy_from_slice(source);
                self.cameras = cameras;
                self.capacity = want;
            } else {
                eax = 0;
            }
        }
        self.count = next;
        Ok(eax)
    }
}

#[cfg(test)]
mod tests;
