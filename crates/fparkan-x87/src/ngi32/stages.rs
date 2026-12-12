use std::cell::RefCell;

use super::texture::{bind_texture, Texture};

// GOG Ngi32.dll RVAs 0x36cf0 and 0x36380, before device filter selection at 0x6940.
pub const EMBM_DESCRIPTOR: [u32; 11] = [10, 2, 0x1003_6380, 32, 1, 0, 0, 1, 3, 3, 1];
#[rustfmt::skip]
pub const EMBM_RECORDS: [[u32; 3]; 32] = [
    [0, 18, 1], [0, 17, 1], [0, 16, 1], [u32::MAX, 15, 1], [u32::MAX, 25, 7],
    [0, 5, 2], [0, 6, 1], [0, 4, 2], [0, 2, 2], [0, 3, 1], [0, 1, 22],
    [1, 18, 1], [1, 17, 1], [1, 16, 1],
    [1, 5, 2], [1, 6, 0], [1, 4, 3], [1, 2, 2], [1, 3, 0], [1, 1, 4],
    [2, 4, 1], [2, 1, 1], [3, 4, 1], [3, 1, 1], [4, 4, 1], [4, 1, 1],
    [5, 4, 1], [5, 1, 1], [6, 4, 1], [6, 1, 1], [7, 4, 1], [7, 1, 1],
];

// Ngi32.dll RVA 0x8750. Sets textures and updates the stage and render-state caches.
#[allow(clippy::too_many_arguments)]
pub fn set_texture_stages<'a>(
    renderer: &mut [u32; 466],
    textures: &mut [Texture],
    device: bool,
    hresult: &mut u32,
    mode: u32,
    first: u32,
    second: u32,
    bump: &[u32; 8],
    resolve: impl FnOnce(u32) -> (&'a [u32; 11], &'a [[u32; 3]]),
    mut emit: impl FnMut([u32; 4]) -> u32,
) -> u32 {
    if !device {
        return 0;
    }
    let mode = if mode != 0 && first == 0 { 0 } else { mode };
    let descriptor_address = *renderer
        .get(32_u32.wrapping_add(mode) as usize)
        .expect("Ngi32.dll RVA 0x8750: descriptor slot outside renderer");
    let (descriptor, records) = resolve(descriptor_address);
    renderer[30] = descriptor[1];

    let mut sources = [first, second, 0, 0];
    if mode == 10 || mode == 11 {
        sources[..2].copy_from_slice(&bump[..2]);
        for (key, &value) in [7, 8, 9, 10, 22, 23].into_iter().zip(&bump[2..]) {
            let cached = &mut renderer[266 + key as usize];
            if *cached != value {
                *cached = value;
                emit([0x94, 0, key, value]);
            }
        }
    }

    let texture_emit = RefCell::new(&mut emit);
    for stage in 0..renderer[31].min(4) {
        let incoming = *sources
            .get(descriptor[6 + stage as usize] as usize)
            .expect("Ngi32.dll RVA 0x8750: texture selector outside sources");
        bind_texture(
            (&mut renderer[..267]).try_into().unwrap(),
            textures,
            stage,
            incoming,
            incoming,
            hresult,
            |receiver, flag, _| texture_emit.borrow_mut()([0x38, receiver, flag, 0]),
            |stage, surface, slot| texture_emit.borrow_mut()([0x8c, stage, surface, slot]),
        );
    }

    let block = *renderer
        .get(46_u32.wrapping_add(mode) as usize)
        .expect("Ngi32.dll RVA 0x8750: state block slot outside renderer");
    *hresult = emit([0x9c, block, *hresult, renderer[60]]);
    let mut eax = 0;
    for &[stage, key, value] in records
        .get(..descriptor[3] as usize)
        .expect("Ngi32.dll RVA 0x8750: missing state records")
    {
        let slot = if stage == u32::MAX {
            eax = key;
            71_u32.wrapping_add(key)
        } else {
            eax = stage.wrapping_mul(25).wrapping_add(key);
            266_u32.wrapping_add(eax)
        };
        *renderer
            .get_mut(slot as usize)
            .expect("Ngi32.dll RVA 0x8750: state slot outside renderer") = value;
    }
    renderer[60] = mode;
    eax
}
