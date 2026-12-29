use super::*;
use crate::ffi::dx7_tests::{
    open_terrain_shade_for_test, prepare_shade_fixture, release_terrain_shade_for_test,
    started_textures,
};
use fparkan_x87::X87Stack;

// GOG Terrain.dll / Ngi32.dll, s7m12-owners.log, supported W rows.
const VECTORS: &str = r#"
W 0 500 400 1 1 40 0 0 0 2 1 1 400 400 469a55baf03b0265 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 0
W 1 400 300 1 1 40 0 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 0
W 2 320 258 0 0 40 0 0 0 0 0 0 0420 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0 0 ffffffff ffffffff 0
W 3 320 258 0 1 40 0 0 0 0 0 0 0420 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0 0 ffffffff ffffffff 0
W 4 320 258 1 0 40 0 0 0 0 0 0 0420 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0 0 ffffffff ffffffff 0
W 5 320 258 1 1 40 1 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 1 0 1
W 6 320 258 1 1 40 2 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 1
W 7 320 258 1 1 40 3 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 1 0 1
W 8 320 258 1 1 40 4 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 1
W 9 320 258 1 1 40 5 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 0
W a 320 258 1 1 40 6 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 0b92dc6a9e482625 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb0440 000000000043c8c702c0 00000000000000800540 00000000000000fe0540 8 8 0 1 0
W 1f 2000 20 2 80000000 80000020 0 0 0 2 1 1 20 20 166593bc58c3f5e5 80 80 41e9f79530dc94e5 bd6b242aa47ec27e 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb1d40 000000000043c8c71bc0 00000000200000801e40 00000000000000fe0540 8 8 0 1 0
W 23 2000 40 2 80000000 80000040 0 0 0 2 1 1 40 40 c6854c2341d595e5 80 80 41e9f79530dc94e5 33343f622884fabe 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000009f14fb1d40 000000000044c8c71bc0 00000000400000801e40 00000000000000fe0540 8 8 0 1 0
W 27 2000 80 2 80000000 80000080 0 0 0 2 1 1 80 80 41e9f79530dc94e5 80 80 41e9f79530dc94e5 cda4ff1599067c7e 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000a014fb1d40 000000000044c8c71bc0 00000000800000801e40 00000000000000fe0540 8 8 0 1 0
W 2b 2000 100 2 80000000 80000100 0 0 0 2 1 1 100 100 89fa6e2de2da2885 80 80 41e9f79530dc94e5 414113180fe05e1e 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000a114fb1d40 000000000045c8c71bc0 00000000000100801e40 00000000000000fe0540 8 8 0 1 0
W 2f 2000 200 2 80000000 80000200 0 0 0 2 1 1 200 200 d61f5c5655989425 80 80 41e9f79530dc94e5 67a8e1912b1b80be 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000a314fb1d40 000000000046c8c71bc0 00000000000200801e40 00000000000000fe0540 8 8 0 1 0
W 33 2000 400 2 80000000 80000400 0 0 0 2 1 1 400 400 469a55baf03b0265 80 80 41e9f79530dc94e5 56c141e4d2485e3e 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000a614fb1d40 000000000049c8c71bc0 00000000000400801e40 00000000000000fe0540 8 8 0 1 0
"#;

const SHADE: u32 = 0x33000000;
const BACKGROUND: u32 = 0xbaadf00d;

fn word(text: &str) -> u32 {
    u32::from_str_radix(text, 16).unwrap()
}

fn hash(bytes: impl IntoIterator<Item = u8>) -> u64 {
    bytes.into_iter().fold(0xcbf29ce484222325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
    })
}

fn set_stack(ngi: &mut Ngi, depth: u32) {
    assert!(depth <= 8);
    ngi.terrain_view.stack = X87Stack::EMPTY;
    let top = (8 - depth) & 7;
    let stack = &mut ngi.terrain_view.stack;
    stack.status = (0x0420 | (top << 11)) as u16;
    for j in 0..depth {
        stack.tags &= !(3 << ((top + j) * 2));
        stack.st[j as usize][7] = 0x80;
        stack.st[j as usize][8] = 0x31 + j as u8;
        stack.st[j as usize][9] = 0x40;
    }
}

fn check_vectors(vectors: &str, count: usize) {
    let mut seen = 0;
    for line in vectors.lines().filter(|line| line.starts_with("W ")) {
        let row: Vec<_> = line.split_ascii_whitespace().collect();
        assert_eq!(row[0], "W");
        let [id, width, height, enable, embm, amp, branch, depth, errors, creates, locks, unlocks] =
            std::array::from_fn(|i| word(row[i + 1]));
        if errors != 0 {
            continue;
        }
        let enabled = enable != 0 && embm != 0;
        let (mut dx7, mut ngi) = started_textures();
        let renderer = ngi.world_renderer;
        ngi.heap.set_word(renderer + 0x28, width, 0x27fa7);
        ngi.heap.set_word(renderer + 0x2c, height, 0x27fa7);
        ngi.heap.set_word(renderer + 0x60, 32, 0x27fa7);
        ngi.heap.set_word(renderer + 0x64, 0, 0x27fa7);
        let driver = ngi.globals.driver_ptr;
        ngi.heap.set_word(driver + 0x49c, 0x4000, 0x7e5a);
        for offset in [0x4b0, 0x4b4, 0x4b8, 0x4bc] {
            ngi.heap.set_word(driver + offset, 0, 0x54b0);
        }
        let refs = ngi.heap.word(renderer + 4, 0);
        let mut shade = vec![0; 0x1950 / 4];
        shade[0xc9c / 4] = renderer;
        shade[0x1668 / 4] = enable;
        shade[0x166c / 4] = embm;
        ngi.heap.blocks.insert(SHADE, shade);
        ngi.terrain_buffers.reflection_71f88 = 0x7bad0011;
        ngi.terrain_buffers.waves_71f84 = 0x7bad0022;
        ngi.terrain_buffers.settings_72c34[33] = amp;
        set_stack(&mut ngi, depth);
        let original_heap = ngi.heap.clone();
        let original_objects = dx7.live_objects();
        let original_head = ngi.lists.textures;
        let calls = dx7.release_log.len();
        ngi.construct_water_27f88(&mut dx7, SHADE);
        let wrappers = [
            ngi.terrain_buffers.reflection_71f88,
            ngi.terrain_buffers.waves_71f84,
        ];
        assert_eq!(
            ngi.heap.word(renderer + 4, 0),
            refs,
            "W {id:x}: renderer references"
        );
        assert!(!ngi.heap.mapped(PAGE_ADDR), "W {id:x}: temporary Page");
        let mut textures = [0; 2];
        let mut surfaces = [0; 2];
        if enabled {
            assert_eq!((creates, locks, unlocks), (2, 1, 1));
            let mut last = original_head;
            for j in 0..2 {
                let p = wrappers[j];
                let wrapper = &ngi.heap.blocks[&p];
                let vt = [0x100650bc, 0x100650b0][j];
                let side = word(row[13 + j * 3]);
                let tex_size = word(row[14 + j * 3]);
                let record_hash = u64::from_str_radix(row[15 + j * 3], 16).unwrap();
                textures[j] = wrapper[1];
                let t = textures[j];
                let tex = &ngi.heap.blocks[&t];
                surfaces[j] = tex[13];
                let surf = surfaces[j];
                assert_eq!(
                    wrapper.as_slice(),
                    &[vt, t, if j == 0 { BACKGROUND } else { t + 0x6c }, side],
                    "W {id:x}: wrapper {j}"
                );
                assert_eq!(tex.len(), 34);
                assert_eq!(
                    &tex[..4],
                    &[LOCKABLE_VTABLE, 1, 0, 1],
                    "W {id:x}: header {j}"
                );
                assert_eq!(
                    (tex[7], tex[10], tex[11], tex[12], tex[13]),
                    (last, 1, renderer, 0, surf),
                    "W {id:x}: texture fields {j}"
                );
                assert_eq!(
                    &tex[14..18],
                    &[0x6d786554, tex_size, tex_size, 1],
                    "W {id:x}: texture header {j}"
                );
                assert_eq!(
                    (tex[21], tex[22], tex[23] & 0xffff),
                    ([0x235, 0x58][j], [2, 7][j], 0x100),
                    "W {id:x}: format {j}"
                );
                assert_eq!(
                    (tex[24], tex[26], tex[27], tex[28], tex[29]),
                    (0, 0, 0, 0, j as u32 * 256)
                );
                assert_eq!(
                    (tex[30], tex[31], tex[32], tex[33] & 0xff),
                    (side, side, 2, 0)
                );
                let spans = &ngi.heap.blocks[&tex[25]];
                assert_eq!(spans.len(), tex_size as usize * 6);
                assert!(
                    spans
                        .chunks_exact(3)
                        .all(|r| r == [0x7fffffff, 0x80000000, BACKGROUND]),
                    "W {id:x}: spans {j}"
                );
                let rect = &ngi.heap.blocks[&tex[9]];
                assert_eq!(rect.len(), 16);
                assert_eq!(&rect[0..4], &[0, 0, tex_size, tex_size]);
                assert_eq!(&rect[8..12], &[0, 0, side, side]);
                assert_eq!(
                    hash(ngi.heap.bytes(tex[9], 0xff60).iter().copied()),
                    record_hash,
                    "W {id:x}: page hash {j}"
                );
                let (desc, attached, pixels, unlock_count) = dx7.texture_level(surf).unwrap();
                assert_eq!(
                    (desc[2], desc[3], desc[4], desc[6], attached),
                    (tex_size, tex_size, tex_size * 2, 1, None)
                );
                let format = if j == 0 {
                    [0x20, 0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0]
                } else {
                    [0x20, 0x80000, 0, 16, 0xff, 0xff00, 0, 0]
                };
                assert_eq!(&desc[18..26], &format);
                assert_eq!(unlock_count, j as u32, "W {id:x}: unlock count {j}");
                if j == 1 {
                    assert_eq!(pixels.len() * 4, 32768);
                    assert_eq!(
                        hash(pixels.iter().flat_map(|w| w.to_le_bytes())),
                        u64::from_str_radix(row[19], 16).unwrap(),
                        "W {id:x}: Du/Dv hash"
                    );
                }
                last = t;
            }
            assert_eq!(ngi.lists.textures, textures[1]);
            let new: Vec<_> = dx7
                .live_objects()
                .into_iter()
                .filter(|o| !original_objects.contains(o))
                .collect();
            assert_eq!(new.len(), creates as usize);
            assert!(surfaces.into_iter().all(|s| new.contains(&(s, 1))));
        } else {
            assert_eq!((creates, locks, unlocks), (0, 0, 0));
            assert_eq!(wrappers, [0x7bad0011, 0x7bad0022]);
            assert_eq!(ngi.heap, original_heap);
            assert_eq!(dx7.live_objects(), original_objects);
        }
        let sw_at = if enabled { 20 } else { 13 };
        let expected_stack = X87Stack {
            status: word(row[sw_at]) as u16,
            tags: word(row[sw_at + 1]) as u16,
            st: std::array::from_fn(|i| {
                let reg = row[sw_at + 2 + i];
                assert_eq!(reg.len(), 20);
                std::array::from_fn(|j| u8::from_str_radix(&reg[2 * j..2 * j + 2], 16).unwrap())
            }),
        };
        assert_eq!(
            ngi.terrain_view.stack, expected_stack,
            "W {id:x}: constructor stack"
        );
        let allocs = word(row[sw_at + 10]);
        let frees = word(row[sw_at + 11]);
        assert_eq!(
            ngi.heap.blocks.len() - original_heap.blocks.len(),
            allocs as usize
        );
        let mut remaining = wrappers;
        let mut kept = 0;
        if branch != 0 {
            for j in 0..2 {
                if branch < 5 && branch % 2 != j as u32 {
                    continue;
                }
                let p = wrappers[j];
                let t = textures[j];
                let flags = if branch < 3 {
                    0
                } else if branch < 5 {
                    0x102
                } else {
                    0x101
                };
                let original = ngi.heap.blocks[&p].clone();
                ngi.heap.set_word(p, 0xfee1dead, 0);
                if branch == 6 {
                    ngi.heap.set_word(t + 4, 2, 0);
                }
                let eax = if j == 0 {
                    ngi.delete_reflection_2c050(&mut dx7, p, flags)
                } else {
                    ngi.delete_waves_2c080(&mut dx7, p, flags)
                };
                assert_eq!(eax, p);
                if flags & 1 == 0 {
                    assert_eq!(ngi.heap.blocks[&p], original);
                    assert!(!ngi.heap.mapped(t));
                    assert!(dx7.texture_words(surfaces[j]).is_none());
                    kept += 1;
                    delete_block(&mut ngi.heap, &mut dx7, p, 0);
                } else {
                    assert!(!ngi.heap.mapped(p));
                }
                if branch == 6 {
                    assert_eq!(ngi.heap.word(t + 4, 0), 1);
                    assert_eq!(release_heap(&mut ngi.lists, &mut ngi.heap, &mut dx7, t), 0);
                }
                remaining[j] = 0;
                if j == 0 {
                    ngi.terrain_buffers.reflection_71f88 = 0;
                } else {
                    ngi.terrain_buffers.waves_71f84 = 0;
                }
            }
        }
        ngi.destroy_water_283a1(&mut dx7, SHADE);
        assert_eq!(
            ngi.terrain_view.stack, expected_stack,
            "W {id:x}: destructor stack"
        );
        assert_eq!(ngi.terrain_buffers.reflection_71f88, remaining[0]);
        assert_eq!(ngi.terrain_buffers.waves_71f84, remaining[1]);
        assert_eq!(ngi.lists.textures, original_head);
        assert_eq!(ngi.heap, original_heap, "W {id:x}: heap after close");
        assert_eq!(
            dx7.live_objects(),
            original_objects,
            "W {id:x}: objects after close"
        );
        assert_eq!(kept, word(row[sw_at + 14]));
        let release_log = &dx7.release_log[calls..];
        let freed = release_log
            .iter()
            .filter(|row| row[0] == 2 && row[1] != 0)
            .count();
        assert_eq!(freed, frees as usize, "W {id:x}: frees");
        let released_surfaces: Vec<_> = release_log
            .iter()
            .filter(|row| row[0] == 7)
            .map(|row| row[1])
            .collect();
        let order = [word(row[sw_at + 12]), word(row[sw_at + 13])];
        let expected_surfaces: Vec<_> = order
            .into_iter()
            .filter(|&i| i != u32::MAX)
            .map(|i| surfaces[i as usize])
            .collect();
        assert_eq!(
            released_surfaces, expected_surfaces,
            "W {id:x}: surface release order"
        );
        seen += 1;
    }
    assert_eq!(seen, count);
    println!("matched {seen} reflection/wave owner lifetimes");
}

#[test]
fn water_owners_match_native_vectors() {
    check_vectors(VECTORS, 17);
}

#[test]
#[ignore]
fn water_owners_match_native_full() {
    let path = std::env::var_os("FPARKAN_S7M12_OWNERS").unwrap();
    check_vectors(&std::fs::read_to_string(path).unwrap(), 52);
}

#[test]
fn water_owners_follow_shade_lifetime() {
    let (mut dx7, mut ngi) = started_textures();
    prepare_shade_fixture(&mut ngi, &mut dx7);
    ngi.terrain_get_world_166a0(&mut dx7);
    ngi.terrain_buffers.settings_72c34[26] = 1;
    ngi.terrain_buffers.settings_72c34[30] = 1;
    ngi.terrain_buffers.settings_72c34[33] = 64;
    let initial = ngi.heap.clone();
    let objects = dx7.live_objects();
    let head = ngi.lists.textures;
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let wrappers = [
        ngi.terrain_buffers.reflection_71f88,
        ngi.terrain_buffers.waves_71f84,
    ];
    let textures = wrappers.map(|p| ngi.heap.word(p + 4, 0));
    let surfaces = textures.map(|tex| ngi.heap.word(tex + 0x34, 0));
    let atlas_wrapper = ngi.heap.word(shade + 0xd28, 0);
    let atlas_texture = ngi.heap.word(atlas_wrapper + 4, 0);
    assert_ne!(atlas_texture, 0);
    assert_eq!(ngi.lists.textures, textures[1]);
    assert_eq!(ngi.heap.word(textures[0] + 0x1c, 0), atlas_texture);
    assert_eq!(ngi.heap.word(atlas_texture + 0x1c, 0), head);
    assert_eq!(ngi.heap.word(textures[1] + 0x1c, 0), textures[0]);
    assert_eq!(
        hash(
            dx7.texture_words(surfaces[1])
                .unwrap()
                .iter()
                .flat_map(|w| w.to_le_bytes())
        ),
        0x0b92dc6a9e482625
    );
    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
    assert_eq!(ngi.heap, initial);
    assert_eq!(dx7.live_objects(), objects);
    assert_eq!(ngi.lists.textures, head);
    assert_eq!(
        [
            ngi.terrain_buffers.reflection_71f88,
            ngi.terrain_buffers.waves_71f84
        ],
        wrappers
    );
}
