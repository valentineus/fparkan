use super::*;

const SETTER: u32 = 0x03431360;
const GETTER: u32 = 0x05400000;
const EXTERNAL: u32 = 0x06200000;
const HR: u32 = 0x88761234;

#[derive(Default)]
struct WorldLog {
    matrices: Vec<[u32; 16]>,
    hr: u32,
}

// Only the WORLD SetTransform is reachable in this test's renderer boundary.
macro_rules! unused_com {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        $(fn $name(&mut self, $($arg: $ty),*) $(-> $ret)? {
            unreachable!(stringify!($name))
        })*
    };
}

impl Com for WorldLog {
    fn device_set_transform(&mut self, device: u32, kind: u32, matrix: &[u32; 16]) -> u32 {
        assert_eq!((device, kind), (0x200, 1));
        self.matrices.push(*matrix);
        self.hr
    }

    unused_com! {
        fn draw_flip_to_gdi(_draw: u32) -> u32;
        fn draw_restore_all(_draw: u32) -> u32;
        fn surface_blt(_surface: u32, _dst: Option<[i32; 4]>, _src: u32, _src_rect: Option<[i32; 4]>, _flags: u32, _fx: u32) -> u32;
        fn surface_blt_fast(_surface: u32, _x: u32, _y: u32, _src: u32, _src_rect: Option<[i32; 4]>, _flags: u32) -> u32;
        fn surface_flip(_surface: u32, _target: u32, _flags: u32) -> u32;
        fn surface_flip_status(_surface: u32, _flags: u32) -> u32;
        fn surface_is_lost(_surface: u32) -> u32;
        fn device_begin_scene(_device: u32) -> u32;
        fn device_end_scene(_device: u32) -> u32;
        fn device_clear(_device: u32, _count: u32, _rect: Option<[i32; 4]>, _flags: u32, _color: u32, _z: u32, _stencil: u32) -> u32;
        fn device_set_material(_device: u32, _material: Option<&[u32; 17]>) -> u32;
        fn device_get_material(_device: u32, _material: Option<&mut [u32; 17]>) -> u32;
        fn device_set_light(_device: u32, _index: u32, _light: Option<&[u32; 26]>) -> u32;
        fn device_get_light(_device: u32, _index: u32, _light: Option<&mut [u32; 26]>) -> u32;
        fn device_light_enable(_device: u32, _index: u32, _enable: u32) -> u32;
        fn device_get_light_enable(_device: u32, _index: u32, _enable: &mut u32) -> u32;
        fn device_set_clip_plane(_device: u32, _index: u32, _plane: Option<&[u32; 4]>) -> u32;
        fn device_get_clip_plane(_device: u32, _index: u32, _plane: Option<&mut [u32; 4]>) -> u32;
        fn sleep(_ms: u32);
        fn get_client_rect(_window: u32, _rect: &mut [i32; 4]) -> u32;
        fn client_to_screen(_window: u32, _point: &mut [i32; 2]) -> u32;
    }
}

fn globals() -> Globals {
    Globals {
        hresult: 0x13572468,
        driver_ptr: 0,
        draw: 0,
        device: 0x200,
        window: 0,
    }
}

#[allow(clippy::too_many_arguments)]
fn rasterize_vector(
    shade: u32,
    other_world: Option<(u32, [u32; 16])>,
    [width, height]: [u32; 2],
    matrix: [u32; 16],
    scale: [u32; 3],
    projection: [u32; 16],
    positions: [[u32; 3]; 3],
    saved: [u32; 16],
    device_matrix: [u32; 16],
    xy: [[u32; 2]; 3],
    hr: u32,
    stack: &mut X87Stack,
    mxcsr: &mut u32,
) {
    let mut heap = Heap::default();
    let getter = if other_world.is_some() {
        GETTER
    } else {
        SETTER
    };
    let mut shade_words = vec![0; 0x1950 / 4];
    shade_words[..2].copy_from_slice(&[0x10065108, 0x100650e8]);
    shade_words[0xc98 / 4] = 0x0f132001;
    shade_words[0xc9c / 4] = SETTER;
    heap.blocks.insert(shade, shade_words);
    let mut renderer = vec![0xa5a5a5a5; RENDERER_BYTES as usize / 4];
    renderer[0] = RENDERER_VTABLE;
    renderer[0x7f0 / 4] = SETTER + 0x800;
    renderer[0x890 / 4] = 0;
    heap.blocks.insert(SETTER, renderer.clone());
    if let Some((offset, matrix)) = other_world {
        let pointer = EXTERNAL + offset;
        let mut other = renderer.clone();
        other[0x7f0 / 4] = pointer;
        other[0x890 / 4] = 0x80000000;
        heap.blocks.insert(GETTER, other);
        heap.blocks.insert(EXTERNAL, vec![0; 17]);
        for (i, byte) in matrix.into_iter().flat_map(u32::to_le_bytes).enumerate() {
            heap.set_byte(pointer + i as u32, byte, 0);
        }
    }
    let mut expected_heap = heap.clone();
    let expected_renderer = renderer_mut(&mut expected_heap, SETTER);
    expected_renderer[0x890 / 4] = 1;
    expected_renderer[0x800 / 4..0x840 / 4].copy_from_slice(&saved);
    let mut surface = [0; 34];
    surface[11] = getter;
    surface[13] = 1;
    surface[27..33].copy_from_slice(&[4, 0, width * 2, width, height, 2]);
    let mut points = Vec::new();
    let mut actor = caster(1, 1.0, 4, Vec::new());
    actor.nodes = Some(vec![ShadowNode {
        component_index: 0,
        node_index: 0,
        unscaled_world_from_local: matrix.map(f32::from_bits),
        scale: scale.map(f32::from_bits),
        batches: Arc::from([ShadowBatch {
            lod: 1,
            positions: positions.map(|p| p.map(f32::from_bits)).to_vec(),
            indices: Vec::new(),
        }]),
    }]);
    let projection = ShadowProjection {
        world_from_shadow: [0.0; 16],
        shadow_from_world: projection.map(f32::from_bits),
        shadow_axis: [0.0; 3],
        opacity: 1.0,
        upper_distance: 0.0,
        lower_distance: 0.0,
        light_strength: 1.0,
    };
    let mut g = globals();
    let mut com = WorldLog {
        hr,
        ..WorldLog::default()
    };
    rasterize_page(
        &mut surface,
        &mut vec![EMPTY_SHADOW_SPAN; height as usize],
        &mut vec![0; (width * height * 2) as usize],
        stack,
        &mut points,
        &actor,
        1,
        projection,
        Some(&mut (shade, &mut heap, &mut g, &mut com)),
        mxcsr,
    );
    assert_eq!(heap, expected_heap);
    assert_eq!(g.hresult, hr);
    assert_eq!(com.matrices, [device_matrix]);
    assert_eq!(points.len(), 3);
    for (point, expected) in points.iter().zip(xy) {
        assert_eq!(point.map(f32::to_bits), expected);
    }
}

#[test]
fn shadow_world_live_batch_with_unaligned_projection() {
    // GOG AutoDemo BATCH f=1, CShade 035e4c20 and projection 035e5908.
    let shade = 0x035e4c20;
    let matrix = [
        0xbf4017ba, 0xbf26fa55, 0xbddb98c3, 0x43ef76f2, 0x3f28db0a, 0xbf3fdc8f, 0xbd68bed9,
        0x444700d3, 0xbd315974, 0xbde82b17, 0x3f7e1bab, 0x3fd0aec6, 0, 0, 0, 0x3f800000,
    ];
    let scale = [0x3f800000; 3];
    let projection = [
        0xba29fd8b, 0xbd455de3, 0xbe3249f5, 0x421bb289, 0x3e38f99f, 0xbb1f514e, 0xae390233,
        0xc2a921ab, 0xbc4cd6c7, 0xbf6dd3d9, 0x3e83a977, 0x443a41d3, 0, 0, 0, 0x3f800000,
    ];
    let positions = [
        [0x3e2b0156, 0x3de88de2, 0xbd4df627],
        [0x3e2b0157, 0x3e90c70d, 0x3bf7fdf0],
        [0x3e6eb826, 0xbe430c49, 0x3bf83cf3],
    ];
    let mut stack = X87Stack {
        status: 0x20,
        ..X87Stack::EMPTY
    };
    let initial = stack;
    let mut mxcsr = 0x1fa2;
    rasterize_vector(
        shade,
        None,
        [64, 64],
        matrix,
        scale,
        projection,
        positions,
        matrix,
        std::array::from_fn(|i| matrix[(i % 4) * 4 + i / 4]),
        [
            [0x41f83b11, 0x41f4923d],
            [0x41f81201, 0x41e9f38c],
            [0x41e9a151, 0x4200b526],
        ],
        0,
        &mut stack,
        &mut mxcsr,
    );
    let mut set_stack = initial;
    let (raw, _) = scale_shadow_matrix_30d00(&mut set_stack, matrix, scale);
    let mut renderer = [0; 0x8cc / 4];
    renderer[0x7f0 / 4] = SETTER + 0x800;
    assert_eq!(raw, matrix);
    set_world_8090(
        &mut renderer,
        SETTER,
        &mut globals(),
        &mut WorldLog::default(),
        &mut set_stack,
        Some(raw),
    );
    assert_eq!(set_stack.status, 0x4020);
    assert_eq!(set_stack.tags, 0xffff);
}

#[test]
fn shadow_world_surface_renderer_reads_a_distinct_world_matrix() {
    // s7k1-world.txt, D d 0 0 1 for the setter's scaled words and
    // D 0 0 0 0 for the getter's independent sample WORLD and XY.
    let sample = [
        0xbf76a77e, 0x3e891446, 0, 0x43ef8fde, 0xbe891446, 0xbf76a77e, 0, 0x4446fd04, 0, 0,
        0x3f800000, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
    ];
    let scaled = [
        0xbdf69c4e, 0x3d090ed8, 0, 0x43ef8fde, 0xbd090e0e, 0xbdf69dba, 0, 0x4446fd04, 0, 0,
        0x3dfffec5, 0x3fcfb9c3, 0, 0, 0, 0x3f800000,
    ];
    let scale = [0x3dfff463, 0x3dfff5dd, 0x3dfffec5];
    let projection = [
        0xba4f185b, 0xbd41a613, 0xbe328aff, 0x42190f79, 0x3e38f74d, 0xbb45cf3c, 0xaeb90485,
        0xc2a84bd4, 0xbc7f1785, 0xbf6e8773, 0x3e816422, 0x443b276a, 0, 0, 0, 0x3f800000,
    ];
    let positions = [
        [0x3f800000, 0x40000000, 0x40400000],
        [0x40200000, 0xc1080000, 0x41000000],
        [0x43fa2492, 0x443bf497, 0x423d0506],
    ];
    let xy = [
        [0x405d07d0, 0x41d8bf71],
        [0xc2a30af2, 0xc1bfe9e0],
        [0x45042369, 0xc53e7f9a],
    ];
    // The actual WORLD pointer may be in a separate block, including with
    // MOVUPS addressing. Exercise both projection alignments as well.
    for shade in [0x035e4c20, 0x035e4c28] {
        for offset in [0, 4, 1] {
            let mut stack = X87Stack::EMPTY;
            stack.st = [fparkan_x87::fld32(1.0); 8];
            let mut mxcsr = 0x1f80;
            rasterize_vector(
                shade,
                Some((offset, sample)),
                [64, 64],
                sample,
                scale,
                projection,
                positions,
                scaled,
                std::array::from_fn(|i| scaled[(i % 4) * 4 + i / 4]),
                xy,
                HR,
                &mut stack,
                &mut mxcsr,
            );
            assert_eq!(mxcsr, 0x1fa0);
        }
    }
}

#[test]
#[ignore = "requires the saved GOG s7k2-live-projection.hex window trace"]
fn shadow_world_live_model_packets_match_original() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/oracle/layer1/render-vtable/s7k2-live-projection.hex");
    let text = std::fs::read_to_string(path).unwrap();
    let mut count = 0;
    for line in text.lines() {
        let row: Vec<_> = line
            .split_whitespace()
            .map(|word| u32::from_str_radix(word, 16).unwrap())
            .collect();
        let row: [u32; 117] = row.try_into().unwrap();
        assert_eq!(row[1], 0xffff);
        assert_eq!(&row[50..53], &[1, 0x800, 0]);
        let mut stack = X87Stack {
            status: row[0].try_into().unwrap(),
            tags: row[1].try_into().unwrap(),
            ..X87Stack::EMPTY
        };
        let mut mxcsr = row[2];
        rasterize_vector(
            row[5].wrapping_sub(0xce8),
            None,
            row[3..5].try_into().unwrap(),
            row[6..22].try_into().unwrap(),
            row[22..25].try_into().unwrap(),
            row[25..41].try_into().unwrap(),
            std::array::from_fn(|i| row[41 + i * 3..44 + i * 3].try_into().unwrap()),
            row[79..95].try_into().unwrap(),
            row[95..111].try_into().unwrap(),
            std::array::from_fn(|i| row[111 + i * 2..113 + i * 2].try_into().unwrap()),
            row[52],
            &mut stack,
            &mut mxcsr,
        );
        assert_eq!(mxcsr, row[53], "packet {count} MXCSR");
        count += 1;
    }
    assert_eq!(count, 906);
    eprintln!("matched {count} live shadow model packets");
}
