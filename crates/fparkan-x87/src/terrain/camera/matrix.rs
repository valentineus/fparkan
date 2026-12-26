use super::Camera;

/// Calls and address-space reads made by Terrain.dll RVA 0x54c70.
/// QueryIid6 and ReadChild return the written interface or read pointer.
/// ReadChild reads the supplied cell without invoking a virtual function.
/// The other return values are ignored by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatrixEvent {
    QueryIid6 {
        receiver: u32,
    },
    Notify {
        receiver: u32,
        source: u32,
        event: u32,
    },
    ReadChild {
        cell: u32,
    },
    RegisterExit {
        callback: u32,
    },
    InvalidateSelf {
        receiver: u32,
    },
}

#[cfg(test)]
mod live;
#[cfg(test)]
mod tests;

type Invoke<'a> = dyn FnMut(&mut Camera, &mut u32, MatrixEvent) -> Result<u32, &'static str> + 'a;

fn notify_children(
    camera: &mut Camera,
    guard: &mut u32,
    invoke: &mut Invoke<'_>,
    source: u32,
    event: u32,
) -> Result<u32, &'static str> {
    let mut index = 0i32;
    let mut count = camera[0x18 / 4];
    while index < count as i32 {
        let cell = camera[0x14 / 4].wrapping_add((index as u32).wrapping_mul(4));
        let child = invoke(camera, guard, MatrixEvent::ReadChild { cell })?;
        if child == 0 {
            return Err(if event == 4 {
                "Terrain.dll RVA 0x54dd5: null child"
            } else {
                "Terrain.dll RVA 0x550db: null child"
            });
        }
        invoke(
            camera,
            guard,
            MatrixEvent::Notify {
                receiver: child,
                source,
                event,
            },
        )?;
        count = camera[0x18 / 4];
        index = index.wrapping_add(1);
    }
    Ok(count)
}

/// Terrain.dll RVA 0x54c70. `this` is the camera's interface at offset +4.
/// `matrix` is the caller's 16-word input. Virtual calls and child-list reads
/// use `invoke`, which may change the camera and guard before returning.
pub fn set_matrix_54c70(
    camera: &mut Camera,
    this: u32,
    selector: u32,
    matrix: &[u32; 16],
    guard: &mut u32,
    mut invoke: impl FnMut(&mut Camera, &mut u32, MatrixEvent) -> Result<u32, &'static str>,
) -> Result<u32, &'static str> {
    if camera[0x120 / 4] == 0 {
        let offset = match selector {
            0 if camera[0x10 / 4] == u32::MAX => Some(0x20),
            0 => return Err("Terrain.dll RVA 0x54d43: scene transform"),
            1 => Some(0x20),
            2 => Some(0x60),
            _ => None,
        };
        if let Some(offset) = offset {
            if matrix == &camera[offset / 4..offset / 4 + 16] {
                return Ok(0x40);
            }
        }
    }

    let object = invoke(camera, guard, MatrixEvent::QueryIid6 { receiver: this })?;
    let dirty = camera[0x120 / 4];
    if dirty == 0 {
        if object == 0 {
            return Err("Terrain.dll RVA 0x54da5: null queried interface");
        }
        invoke(
            camera,
            guard,
            MatrixEvent::Notify {
                receiver: object,
                source: object,
                event: 8,
            },
        )?;
        let parent = camera[0x0c / 4];
        if parent != 0 {
            invoke(
                camera,
                guard,
                MatrixEvent::Notify {
                    receiver: parent,
                    source: object,
                    event: 0,
                },
            )?;
        }
        notify_children(camera, guard, &mut invoke, object, 4)?;
    }

    if *guard & 1 == 0 {
        *guard |= 1;
        invoke(
            camera,
            guard,
            MatrixEvent::RegisterExit {
                callback: 0x10055100,
            },
        )?;
    }

    match selector {
        0 if camera[0x10 / 4] != u32::MAX => {
            return Err("Terrain.dll RVA 0x54ff6: scene transform");
        }
        0 | 1 => {}
        2 if camera[0x0c / 4] != 0 => {
            return Err("Terrain.dll RVA 0x54e3c: parent transform");
        }
        2 => {}
        _ => return Err("Terrain.dll RVA 0x54e1d: invalid selector"),
    }
    camera[0x20 / 4..0x60 / 4].copy_from_slice(matrix);
    invoke(
        camera,
        guard,
        MatrixEvent::InvalidateSelf { receiver: this },
    )?;

    if dirty != 0 {
        return Ok(dirty);
    }
    invoke(
        camera,
        guard,
        MatrixEvent::Notify {
            receiver: object,
            source: object,
            event: 9,
        },
    )?;
    let parent = camera[0x0c / 4];
    if parent != 0 {
        invoke(
            camera,
            guard,
            MatrixEvent::Notify {
                receiver: parent,
                source: object,
                event: 1,
            },
        )?;
    }
    notify_children(camera, guard, &mut invoke, object, 5)
}
