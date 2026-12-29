use super::*;
use crate::ffi::dx7_tests::{
    construct_terrain_shade_for_test, prepare_shade_fixture, started_textures,
};
use crate::ffi::terrain_view::{CameraPair, TerrainView, COMPONENT_ADDRESS};

// Terrain.dll RVA 0x13cf0, paired T rows from s7m23-reflect0.log.
const REFLECTION_VECTORS: &str = r#"
T 0 0 1 320 258 200 336ebb8 0 0 0 5 14800405 0 0 0 2c 0 0000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
T 0 0 1 320 258 200 336ebb8 0 0 1 6 18000012 0 0 0 2c 0 0000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
T 0 80000000 ffffffff 0 80000000 ffffffff 0 2 0 0 5 14800405 0 0 0 2c 0 7120 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
T 0 80000000 ffffffff 0 80000000 ffffffff 0 2 0 1 6 18000012 0 0 0 2c 0 7120 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000
T 1 0 1 320 258 200 336ebb8 0 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 0 1 320 258 200 336ebb8 0 0 1 6 2d 0 0 4 2d 1 1 1 3 3e9b27ce 3fd9999a 0 0 320 258 1 0 0 0 3fd9999a 1 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 0 1 500 400 400 a015c40 0 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 0 1 500 400 400 a015c40 0 0 1 6 2d 0 0 4 2d 1 1 1 3 3e9b27ce 3fd9999a 0 0 500 400 1 0 0 0 3fd9999a 1 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 0 1 0 80000000 ffffffff 0 5 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 5820 003f 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 0 1 0 80000000 ffffffff 0 5 0 1 6 2d 0 0 4 2d 1 1 1 3 3e9b27ce 3fd9999a 0 0 0 80000000 1 0 0 0 3fd9999a 1 5820 003f 00000000000000803140 00000000000000803240 00000000000000803340 00000000000000803440 00000000000000803540 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 0 ffffffff 0 80000000 ffffffff 0 0 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 0 ffffffff 0 80000000 ffffffff 0 0 0 1 6 2d 0 0 4 2d 1 1 1 3 3e9b27ce 3fd9999a 0 0 0 80000000 1 0 0 0 3fd9999a 1 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 1 320 258 200 336ebb8 0 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 320 258 200 336ebb8 0 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 200 200 2 0 336ebb8 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 1 500 400 400 a015c40 0 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 500 400 400 a015c40 0 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 400 400 2 0 a015c40 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 1 0 80000000 ffffffff 0 2 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 7020 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 0 80000000 ffffffff 0 2 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 ffffffff ffffffff 2 0 0 2 3fd9999a 2 7020 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 12dd9314 320 258 200 336ebb8 0 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 12dd9314 320 258 200 336ebb8 0 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 200 200 2 0 336ebb8 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 80000000 1 500 400 400 a015c40 0 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 80000000 1 500 400 400 a015c40 0 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 400 400 2 0 a015c40 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 80000000 ffffffff 0 80000000 ffffffff 0 0 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 80000000 ffffffff 0 80000000 ffffffff 0 0 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 ffffffff ffffffff 2 0 0 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 100 0 1 320 258 200 336ebb8 0 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 100 0 1 320 258 200 336ebb8 0 0 1 6 2d 0 0 4 2d 1 1 1 3 3e9b27ce 3fd9999a 0 0 320 258 1 0 0 0 3fd9999a 1 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 100 80000000 ffffffff 0 80000000 ffffffff 0 2 0 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 7020 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 100 80000000 ffffffff 0 80000000 ffffffff 0 2 0 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 ffffffff ffffffff 2 0 0 2 3fd9999a 2 7020 0fff 00000000000000803140 00000000000000803240 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 1 320 258 200 12345678 0 5 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 320 258 200 12345678 0 5 1 6 2d 0 0 4 2d 1 2 1 3 3e9b27ce 3fd9999a 0 0 200 200 2 0 12345678 2 3fd9999a 2 4020 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 da545b8e7ea7f4a8fe3f 0000000000ce279bfd3f
T 1 1 1 320 258 200 12345678 0 1 0 5 dead0042 13e66 4 1 2d 0
T 1 1 1 320 258 200 12345678 0 2 0 5 dead0042 13dcc 0 0 2c 0
T 1 1 1 320 258 200 12345678 0 3 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 320 258 200 12345678 0 3 1 6 dead0042 13ea1 4 4 2e 1 2 0 3 3e9b27ce 3fd9999a 0 0 320 258 1 0 0 0 3fd9999a 2
T 1 1 1 320 258 200 12345678 0 4 0 5 2d 0 0 4 2d 1 2 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 1 1 320 258 200 12345678 0 4 1 6 dead0042 13e66 4 4 2e 0
"#;

const LANDSCAPE_SCENE: u32 = 0x3c600004;
const COLL: u32 = 0x39000000;
const EFFECT: u32 = 0x3c605000;
const DRIVER: u32 = 0x3c601000;
const DRIVER_ID: u32 = 0x3c601600;
const WRAPPER: u32 = 0x3c602000;
const LIST: u32 = 0x3c603000;
const LISTENER: u32 = 0x3c604000;
const OWNER: u32 = OWNER_ADDRESS.wrapping_sub(0x6000);
const COMPONENT: u32 = COMPONENT_ADDRESS.wrapping_sub(0x6000);
const PRIMITIVE: u32 = 0x45182345;
const RENDERER_FLAGS: u32 = 0x2f3bcc10;
const ESP: u32 = 0x001a_f400;

fn install_coll(ngi: &mut Ngi, scene: u32) {
    let mut coll = vec![0; 0x44 / 4];
    coll[0] = 0x1003_c178;
    coll[1] = 0x1003_c170;
    coll[2] = scene;
    ngi.heap.blocks.insert(COLL, coll);
}

fn install_effect(ngi: &mut Ngi, scene: u32) {
    ngi.heap.blocks.insert(EFFECT, vec![0; 0xb8 / 4]);
    fparkan_fx::manager::construct_3ae0(&mut ngi.heap, EFFECT, scene, EFFECT_IMAGE);
    let slot = scene.wrapping_add(0x7be4);
    if !ngi.heap.mapped(slot) {
        ngi.heap.blocks.insert(slot, vec![0]);
    }
    ngi.heap.set_word(slot, EFFECT, 0xedfb);
    let system = scene.wrapping_add(0x7bdc);
    if !ngi.heap.mapped(system) {
        ngi.heap.blocks.insert(system, vec![0]);
    }
}

#[test]
fn effect_initialization_requires_the_world3d_shade_owner() {
    let (mut dx7, mut ngi) = started_textures();
    let base = 0x3600_0000;
    let scene = base + 4;
    let mut landscape = vec![0; 0x7d40 / 4];
    landscape[0] = 0x1006_44d0;
    landscape[1] = LANDSCAPE_TABLE;
    ngi.heap.blocks.insert(base, landscape);
    install_effect(&mut ngi, scene);
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 0);
    let allocation = 0x3d00_0000;
    dx7.queue_news([allocation]);

    assert_eq!(
        ngi.notify_landscape_effect_13d43(&mut dx7, scene, 0),
        Err(LandscapeEffectError::ShadeOwner { allocation })
    );
    // Queries precede GetShade, and the clock is stored only after the imports.
    assert_eq!(ngi.heap.word(EFFECT + 0x0c, 0), scene);
    assert_eq!(ngi.heap.word(EFFECT + 0x18, 0), scene + 0x134);
    assert_eq!(ngi.heap.word(EFFECT + 0x38, 0), 0);
    assert_eq!(ngi.terrain_buffers.shade_flag_72048, 1);
    assert!(ngi.heap.mapped(allocation));
    assert_eq!(ngi.terrain_buffers.shade_71f78, 0);
}

#[test]
fn failed_shade_allocation_is_cached_and_effect_initialization_continues() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    let base = 0x3600_0000;
    let scene = base + 4;
    let mut landscape = vec![0; 0x7d40 / 4];
    landscape[0] = 0x1006_44d0;
    landscape[1] = LANDSCAPE_TABLE;
    ngi.heap.blocks.insert(base, landscape);
    install_effect(&mut ngi, scene);
    dx7.queue_news([0]);

    for _ in 0..2 {
        assert_eq!(
            ngi.notify_landscape_effect_13d43(&mut dx7, scene, 0),
            Ok(ngi.world_7951a4)
        );
        assert_eq!(ngi.terrain_buffers.shade_flag_72048, 1);
        assert_eq!(ngi.terrain_buffers.shade_71f78, 0);
        assert_eq!(ngi.heap.word(EFFECT + 0x14, 0), 0);
        assert_eq!(ngi.heap.word(EFFECT + 0x30, 0), ngi.world_queue_79516c);
        assert_eq!(ngi.heap.word(EFFECT + 0x34, 0), ngi.world_7951a4);
        assert_eq!(dx7.answers_left(), 0);
    }
}

#[test]
fn landscape_effect_failure_precedes_the_sound_group_read() {
    let (mut dx7, mut ngi) = started_textures();
    let base = 0x3600_0000;
    let scene = base + 4;
    let mut landscape = vec![0; 0x7d40 / 4];
    landscape[0] = 0x1006_44d0;
    landscape[1] = LANDSCAPE_TABLE;
    // The null sound group would fault if read before the Effect call.
    landscape[(4 + 0x7bec) / 4] = COLL;
    ngi.heap.blocks.insert(base, landscape);
    install_coll(&mut ngi, scene);
    install_effect(&mut ngi, scene);
    dx7.queue_news([0x3d00_0000]);

    let error = ngi.notify_landscape_13cf0(&mut dx7, scene, 0).unwrap_err();
    assert!(error.contains("Terrain.dll RVA 0x13d43"), "{error}");
    assert!(error.contains("Terrain.dll RVA 0x2774e"), "{error}");
    assert_eq!(ngi.heap.word(COLL + 0x0c, 0), scene);
    assert_eq!(ngi.heap.word(EFFECT + 0x0c, 0), scene);
    assert_eq!(ngi.heap.word(EFFECT + 0x38, 0), 0);
}

struct ReflectionRow<'a> {
    text: &'a str,
    input: [u32; 9],
    phase: u32,
    ret: u32,
    ip: u32,
    address: u32,
    allocations: u32,
    refs: u32,
    camera: Option<[u32; 15]>,
    x87: Option<X87Stack>,
}

impl<'a> ReflectionRow<'a> {
    fn parse(text: &'a str) -> Self {
        let mut words = text.strip_prefix("T ").unwrap().split_ascii_whitespace();
        let mut word = || u32::from_str_radix(words.next().expect(text), 16).unwrap();
        let input = std::array::from_fn(|_| word());
        let phase = word();
        word(); // Boundary calls before 0x13dab.
        let ret = word();
        let ip = word();
        let address = word();
        let allocations = word();
        let refs = word();
        let camera = (word() != 0).then(|| std::array::from_fn(|_| word()));
        let x87 = if ip == 0 {
            let status = word() as u16;
            let tags = word() as u16;
            let st = std::array::from_fn(|_| {
                let bytes = words.next().expect(text);
                assert_eq!(bytes.len(), 20, "{text}");
                std::array::from_fn(|i| u8::from_str_radix(&bytes[2 * i..2 * i + 2], 16).unwrap())
            });
            Some(X87Stack { status, tags, st })
        } else {
            None
        };
        assert!(words.next().is_none(), "{text}");
        Self {
            text,
            input,
            phase,
            ret,
            ip,
            address,
            allocations,
            refs,
            camera,
            x87,
        }
    }
}

// s7m23-reflect0.cpp prep11, the input image at both calls to Terrain.dll 0x13cf0.
fn input_stack(depth: usize) -> X87Stack {
    let top = (8 - depth) & 7;
    let mut stack = X87Stack::EMPTY;
    stack.status = (if depth == 0 { 0 } else { 0x4120 }) | ((top as u16) << 11);
    for i in 0..depth {
        stack.tags &= !(3 << ((top + i) * 2));
        stack.st[i][7..].copy_from_slice(&[0x80, 0x31 + i as u8, 0x40]);
    }
    stack
}

// Scene, device and CShade inputs used by the Terrain.dll 0x13dab captures.
fn reflection_fixture(input: [u32; 9]) -> (Dx7, Ngi) {
    let [flag, embm, _, width, height, side, texture, _, miss] = input;
    let (mut dx7, mut ngi) = started_textures();
    ngi.terrain_view = TerrainView::new();
    let window = dx7.window();
    assert!(ngi.open_sound_11900(&mut dx7, window));
    let sound = ngi.sound.singleton_3a580;
    prepare_shade_fixture(&mut ngi, &mut dx7);
    construct_terrain_shade_for_test(&mut ngi, &mut dx7);
    ngi.terrain_buffers.settings_72c34[26] = flag;
    ngi.terrain_buffers.settings_72c34[30] = embm;
    ngi.terrain_buffers.primitive_buffers[0] = PRIMITIVE;
    ngi.heap
        .blocks
        .insert(WRAPPER, vec![0x100650bc, texture, 0, side]);
    ngi.terrain_buffers.reflection_71f88 = if miss == 3 { 0 } else { WRAPPER };

    let renderer = ngi.drivers.renderer;
    let words = ngi.heap.blocks.get_mut(&renderer).unwrap();
    words[1] = 44;
    words[0x28 / 4] = width;
    words[0x2c / 4] = height;
    words[0x60 / 4] = 32;
    words[0x64 / 4] = RENDERER_FLAGS;
    if miss == 2 {
        ngi.drivers.renderer = 0;
    }
    let mut driver = vec![0; 0x51c / 4];
    driver[0x49c / 4] = 0x4000;
    driver[0x14 / 4] = DRIVER_ID;
    ngi.heap.blocks.insert(DRIVER, driver);
    ngi.heap.blocks.insert(DRIVER_ID, vec![0; 4]);
    ngi.globals.driver_ptr = DRIVER;
    ngi.data.formats = [[0; 17]; 9];
    // The captured sound object already holds the landscape's reference.
    ngi.heap.set_word(sound + 0x50, 2, 0xc918);
    (dx7, ngi)
}

fn camera_words(pair: &CameraPair) -> [u32; 15] {
    let mut words = [0; 15];
    words[..5]
        .copy_from_slice(&[0x1a0, 0x164, 0x168, 0x15c, 0x180].map(|offset| pair.owner[offset / 4]));
    words[5..].copy_from_slice(
        &[
            0x10, 0x14, 0x18, 0x1c, 0x224, 0x228, 0x22c, 0x230, 0x234, 0x280,
        ]
        .map(|offset| pair.component[offset / 4]),
    );
    words
}

fn check_reflection_vectors<'a>(vectors: impl Iterator<Item = &'a str>) -> usize {
    let mut rows = vectors
        .filter(|row| !row.is_empty())
        .map(ReflectionRow::parse);
    let mut count = 0;
    while let Some(first) = rows.next() {
        assert_eq!(first.phase, 0, "{}", first.text);
        let second = if first.ip == 0 {
            let row = rows.next().expect("second call for the same camera");
            assert_eq!(row.phase, 1, "{}", row.text);
            assert_eq!(row.input, first.input, "{}", row.text);
            Some(row)
        } else {
            None
        };
        let [flag, _, clock, _, _, _, _, depth, miss] = first.input;
        let (mut dx7, mut ngi) = reflection_fixture(first.input);
        let sound = ngi.sound.singleton_3a580;
        let shade = ngi.terrain_buffers.shade_71f78;
        let shader = ngi.terrain_buffers.shader.object_72068;
        let renderer = ngi.world_renderer;

        let list = if miss == 5 { 0 } else { LIST };
        dx7.queue_news([list, LISTENER]);
        let before = ngi.heap.clone();
        let answers_before = dx7.answers_left();
        let calls_before = dx7.release_log.len();
        let objects = dx7.live_objects();
        let mut owner_allocations = 0;
        let mut last_refs = 44;
        for row in [Some(first), second].into_iter().flatten() {
            let context = row.text;
            let game_ms = if row.phase == 0 { 0 } else { clock };
            if row.phase == 1 && miss == 4 {
                ngi.terrain_view.reflection_71f80 = 0;
            }
            ngi.terrain_view.stack = input_stack(depth as usize);
            let original_allocations = owner_allocations;
            let result =
                ngi.init_reflection_13dab(&mut dx7, LANDSCAPE_SCENE, game_ms, ESP, |size| {
                    assert_eq!(size, 0x1a4, "{context}");
                    owner_allocations += 1;
                    if miss == 1 {
                        0
                    } else {
                        OWNER
                    }
                });
            if let Some(expected) = row.x87 {
                assert_eq!(result.unwrap(), (flag != 0).then_some(row.ret), "{context}");
                assert_eq!(ngi.terrain_view.stack, expected, "{context}");
            } else {
                assert_eq!(
                    result.unwrap_err(),
                    format!(
                        "Terrain.dll RVA {:#x}: access to unmapped address {:#x}",
                        row.ip, row.address
                    ),
                    "{context}"
                );
            }
            assert_eq!(
                owner_allocations - original_allocations,
                usize::from(flag != 0 && game_ms == 0 && miss != 2),
                "{context}"
            );
            let pair = &ngi.terrain_view.reflection;
            let recorded_allocations = owner_allocations + answers_before - dx7.answers_left()
                + usize::from(pair.component_address != 0);
            assert_eq!(recorded_allocations, row.allocations as usize, "{context}");
            assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), row.refs, "{context}");
            assert_eq!(dx7.release_log.len(), calls_before, "{context}");
            last_refs = row.refs;
            let saved = ngi.terrain_view.reflection_71f80;
            if let Some(expected) = row.camera {
                assert_eq!(saved, OWNER, "{context}");
                assert_eq!(
                    (pair.owner_address, pair.component_address),
                    (OWNER, COMPONENT),
                    "{context}"
                );
                assert_eq!(pair.wrapper, [0; 3], "{context}");
                assert_eq!(pair.owner[0], 0x100665b4, "{context}");
                assert_eq!(pair.owner[1], 0x10066558, "{context}");
                assert_eq!(pair.component[0], 0x10066344, "{context}");
                assert_eq!(
                    pair.owner[0x184 / 4..=0x194 / 4],
                    [renderer, shade, shade + 4, shader + 4, LISTENER],
                    "{context}"
                );
                assert_eq!(
                    pair.owner[0x198 / 4..=0x19c / 4],
                    [COMPONENT + 8, COMPONENT],
                    "{context}"
                );
                assert_eq!(pair.owner[2], 0, "{context}");
                assert_eq!(pair.owner[0x138 / 4], 0, "{context}");
                assert_eq!(pair.owner[5], list, "{context}");
                assert_eq!(ngi.heap.mapped(LIST), list != 0, "{context}");
                assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), 2, "{context}");
                assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), LISTENER, "{context}");
                assert_eq!(ngi.heap.word(LISTENER, 0x4fb7a), 0x10031728, "{context}");
                assert_eq!(
                    ngi.heap.word(LISTENER + 0xc, 0xd0e0),
                    OWNER + 4,
                    "{context}"
                );
                assert_eq!(pair.component[3], OWNER, "{context}");
                assert_eq!(
                    pair.component[0x238 / 4..=0x23c / 4],
                    [OWNER + 4, OWNER],
                    "{context}"
                );
                assert_eq!(pair.component[0x288 / 4], 1, "{context}");
                assert_eq!(
                    pair.component[0x21c / 4..=0x220 / 4],
                    if game_ms == 0 {
                        [0; 2]
                    } else {
                        [renderer, PRIMITIVE]
                    },
                    "{context}"
                );
                if game_ms != 0 {
                    assert_eq!(
                        [0x13c, 0x140, 0x154, 0x158].map(|offset| pair.owner[offset / 4]),
                        [RENDERER_FLAGS, ESP + 0x10, renderer, ESP + 0x4c],
                        "{context}"
                    );
                }
                assert_eq!(camera_words(pair), expected, "{context}");
            } else {
                assert_eq!(saved, 0, "{context}");
                assert_eq!(pair.wrapper, [0; 3], "{context}");
            }
            assert_eq!(dx7.live_objects(), objects, "{context}");
            count += 1;
        }

        let saved = ngi.terrain_view.reflection_71f80;
        if saved == 0 {
            assert_eq!(ngi.delete_reflection_10050(&mut dx7), 0);
            assert_eq!(ngi.terrain_view.reflection_71f80, saved);
            assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), last_refs);
            assert_eq!(dx7.release_log.len(), calls_before);
        } else {
            assert_eq!(ngi.delete_reflection_10050(&mut dx7), saved);
            assert_eq!(ngi.terrain_view.reflection_71f80, saved);
            assert_eq!(ngi.terrain_view.reflection.owner_address, 0);
            assert_eq!(ngi.terrain_view.reflection.component_address, 0);
            assert_eq!(ngi.terrain_view.reflection.wrapper, [0; 3]);
            assert_eq!(ngi.heap.word(sound + 0x6c, 0xd24f), 0);
            assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), last_refs - 1);
            let mut expected = before;
            // On the recorded 0x13ea1 fault, the temporary reference survives.
            expected.set_word(renderer + 4, last_refs - 1, 0x7d8c);
            assert_eq!(ngi.heap, expected);
            let expected_deletes: Vec<_> = [LISTENER, list]
                .into_iter()
                .filter(|&address| address != 0)
                .map(|address| [2, address, 0, 0])
                .collect();
            assert_eq!(dx7.release_log[calls_before..], expected_deletes);
        }
        assert_eq!(dx7.live_objects(), objects);
    }
    count
}

#[test]
fn add_landscape_initializes_and_releases_one_reflection_camera() {
    let (mut dx7, mut ngi) = reflection_fixture([1, 0, 0, 800, 600, 256, 0, 0, 0]);
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    ngi.acquire_terrain_world_14198(&mut dx7);
    ngi.initialize_landscape_system_globals_for_test();
    let base = 0x3600_0000;
    let scene = base + 4;
    let group = base + 0x9000;
    let system = 0x3800_0000;
    let list = 0x3700_0000;
    let listener = 0x3700_1000;
    let mut landscape = vec![0; 0x7d40 / 4];
    landscape[0] = 0x100644d0;
    landscape[1] = 0x10064474;
    landscape[(4 + 0x134) / 4] = 0x10064404;
    landscape[(4 + 0x7be8) / 4] = system;
    landscape[(4 + 0x7bec) / 4] = COLL;
    landscape[(4 + 0x7bf0) / 4] = group;
    landscape[(4 + 0x7ccc) / 4] = 0x1234_5678;
    let mut expected_landscape = landscape.clone();
    expected_landscape[(4 + 0x7ccc) / 4] = base + 0x138;
    expected_landscape[(4 + 0x7be4) / 4] = EFFECT;
    ngi.heap.blocks.insert(base, landscape);
    install_effect(&mut ngi, scene);
    ngi.create_landscape_light_ed96_for_test(&mut dx7, base, scene);
    let light = ngi.heap.word(base + 0x7bfc, 0);
    expected_landscape[0x7bfc / 4] = light;
    install_coll(&mut ngi, scene);
    ngi.heap.blocks.insert(group, vec![SOUND_GROUP_VTABLE]);
    let mut system_words = vec![0; 0x1cc / 4];
    system_words[0] = 0x10039810;
    system_words[0xc / 4] = scene;
    ngi.heap.blocks.insert(system, system_words);
    dx7.queue_news([list, listener]);

    let renderer = ngi.drivers.renderer;
    let sound = ngi.sound.singleton_3a580;
    let renderer_refs = ngi.heap.word(renderer + 4, 0x7d83);
    let sound_refs = ngi.heap.word(sound + 0x50, 0xc914);
    let sound_head = ngi.heap.word(sound + 0x6c, 0xc8e3);
    let releases = dx7.release_log.len();

    ngi.add_landscape_8310(&mut dx7, scene, 42).unwrap();
    let pair = ngi.terrain_view.reflection;
    let owner = ngi.terrain_view.reflection_71f80;
    assert_ne!(owner, 0);
    assert_eq!(pair.owner_address, owner);
    assert_ne!(pair.component_address, 0);
    assert_eq!(pair.owner[0x19c / 4], pair.component_address);
    assert_eq!(pair.component[0], 0x10066344);
    assert_eq!(pair.owner[5], list);
    assert_eq!(pair.owner[0x194 / 4], listener);
    assert_eq!(pair.component[0x224 / 4], 1);
    assert_eq!(&pair.component[0x10 / 4..0x20 / 4], &[0, 0, 800, 600]);
    assert_eq!(ngi.heap.blocks[&base], expected_landscape);
    assert_eq!(ngi.heap.word(COLL + 0x0c, 0), scene);
    assert_eq!(ngi.heap.word(COLL + 0x10, 0), 0);
    assert_eq!(ngi.heap.word(COLL + 0x14, 0), 0);
    assert_eq!(ngi.heap.word(COLL + 0x18, 0), ngi.world_queue_79516c);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), renderer_refs + 1);
    assert_eq!(dx7.answers_left(), 0);
    assert_eq!(dx7.release_log.len(), releases);

    assert_eq!(ngi.delete_reflection_10050(&mut dx7), owner);
    assert_eq!(ngi.terrain_view.reflection.owner_address, 0);
    assert_eq!(ngi.terrain_view.reflection.component_address, 0);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), renderer_refs);
    assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), sound_refs);
    assert_eq!(ngi.heap.word(sound + 0x6c, 0xd24f), sound_head);
    assert!(!ngi.heap.mapped(list) && !ngi.heap.mapped(listener));
    assert_eq!(ngi.heap.blocks[&base], expected_landscape);
    assert!(ngi.heap.mapped(group));
    assert_eq!(dx7.release_log.len(), releases + 2);
    assert_eq!(ngi.heap.word(system + 0x10, 0), scene + 0x134);
    assert_eq!(ngi.heap.word(system + 0x18, 0), ngi.world_7951a4);
    for (offset, value) in [
        (0x0c, scene),
        (0x10, 0),
        (0x14, ngi.terrain_buffers.shade_71f78),
        (0x18, scene + 0x134),
        (0x1c, 0),
        (0x20, scene + 0x13c),
        (0x24, 0),
        (0x28, light),
        (0x2c, group),
        (0x30, ngi.world_queue_79516c),
        (0x34, ngi.world_7951a4),
        (0x38, 42.0f32.to_bits()),
    ] {
        assert_eq!(
            ngi.heap.word(EFFECT + offset, 0),
            value,
            "Effect +{offset:#x}"
        );
    }
    ngi.release_landscape_light_100c9_for_test(&mut dx7, scene);
    ngi.close_terrain_world_144fa(&mut dx7);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}

#[test]
fn reflection_init_matches_original_vectors() {
    assert_eq!(check_reflection_vectors(REFLECTION_VECTORS.lines()), 36);
}

#[test]
fn reflection_double_zero_keeps_the_first_camera_live() {
    // First T, T and D from s7m23-repeat.log. The D fields are decimal.
    const VECTORS: &str = r#"
T 1 0 0 320 258 200 336ebb8 0 0 0 5 2d 0 0 4 2d 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
T 1 0 0 320 258 200 336ebb8 0 0 1 5 2e 0 0 4 2e 1 1 0 0 0 0 0 0 140 c8 1 0 0 0 3f800000 0 4000 ffff 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 00000000000000000000 0000000000000080ff3f
D 45 2 1 4
"#;
    let mut rows = VECTORS.trim().lines();
    let first = ReflectionRow::parse(rows.next().unwrap());
    let second = ReflectionRow::parse(rows.next().unwrap());
    let mut end = rows
        .next()
        .unwrap()
        .strip_prefix("D ")
        .unwrap()
        .split_ascii_whitespace();
    let [refs, sound_refs, linked, frees]: [u32; 4] =
        std::array::from_fn(|_| end.next().unwrap().parse().unwrap());
    assert!(rows.next().is_none() && end.next().is_none());
    assert_eq!(first.input, second.input);
    assert_eq!((first.phase, second.phase), (0, 1));
    assert_eq!(first.input[2], 0);
    let (mut dx7, mut ngi) = reflection_fixture(first.input);
    let renderer = ngi.world_renderer;
    let sound = ngi.sound.singleton_3a580;
    let group = 0x3c607400;
    let mut landscape = vec![0; 0x278 / 4];
    landscape[0] = 0x1006_44d0;
    landscape[1] = 0x1006_4474;
    ngi.heap.blocks.insert(LANDSCAPE_SCENE - 4, landscape);
    install_effect(&mut ngi, LANDSCAPE_SCENE);
    install_coll(&mut ngi, LANDSCAPE_SCENE);
    ngi.heap.blocks.insert(LANDSCAPE_SCENE + 0x7bec, vec![COLL]);
    ngi.heap.blocks.insert(
        group,
        vec![SOUND_GROUP_VTABLE, 1, LANDSCAPE_SCENE, 0, 0, 0, 0, 0],
    );
    ngi.heap
        .blocks
        .insert(LANDSCAPE_SCENE + 0x7bf0, vec![group]);
    ngi.heap.blocks.insert(LANDSCAPE_SCENE + 0x7bf8, vec![0]);
    ngi.create_landscape_light_ed96_for_test(&mut dx7, LANDSCAPE_SCENE - 4, LANDSCAPE_SCENE);
    let light = ngi.heap.word(LANDSCAPE_SCENE + 0x7bf8, 0);
    let second_list = LIST + 0x100;
    let second_listener = LISTENER + 0x100;
    dx7.queue_news([LIST, LISTENER, second_list, second_listener]);
    let calls = dx7.release_log.len();
    let answers = dx7.answers_left();

    ngi.terrain_view.stack = input_stack(first.input[7] as usize);
    ngi.notify_landscape_13cf0(&mut dx7, LANDSCAPE_SCENE, 0)
        .unwrap();
    let old = ngi.terrain_view.reflection;
    let mut expected = ngi.heap.clone();
    assert_eq!(ngi.terrain_view.stack, first.x87.unwrap());
    assert_eq!(camera_words(&old), first.camera.unwrap());
    assert_eq!(ngi.terrain_view.reflection_71f80, OWNER);
    assert_eq!(
        (old.owner_address, old.component_address),
        (OWNER, COMPONENT)
    );
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), first.refs);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), first.ret);
    assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), LISTENER);
    assert_eq!(answers - dx7.answers_left(), first.allocations as usize - 2);

    ngi.terrain_view.stack = input_stack(second.input[7] as usize);
    ngi.notify_landscape_13cf0(&mut dx7, LANDSCAPE_SCENE, 0)
        .unwrap();
    let shade = ngi.terrain_buffers.shade_71f78;
    for (header, value) in fparkan_terrain::shade_lights::HEADERS.into_iter().zip([
        light,
        LANDSCAPE_SCENE + 0x134,
        LANDSCAPE_SCENE,
    ]) {
        let data = expected.word(shade + header, 0);
        expected.set_word(shade + header + 4, 2, 0);
        expected.set_word(data + 4, value, 0);
    }
    let pair = ngi.terrain_view.reflection;
    let saved = OWNER - 0x2000;
    assert_eq!(ngi.terrain_view.stack, second.x87.unwrap());
    assert_eq!(camera_words(&pair), second.camera.unwrap());
    assert_eq!(ngi.terrain_view.reflection_71f80, saved);
    assert_eq!(
        (pair.owner_address, pair.component_address),
        (saved, COMPONENT - 0x2000)
    );
    assert_eq!(pair.wrapper, [0; 3]);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), second.refs);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), second.ret);
    assert_eq!(
        answers - dx7.answers_left(),
        (first.allocations + second.allocations) as usize - 4
    );
    assert_eq!(dx7.release_log.len(), calls);
    assert_eq!(ngi.heap.word(sound + 0x6c, 0xc8e3), second_listener);
    assert_eq!(ngi.heap.word(second_listener + 0x74, 0xc8e6), LISTENER);
    assert_eq!(ngi.heap.blocks[&OWNER], old.owner);
    assert_eq!(ngi.heap.blocks[&COMPONENT], old.component);
    assert_eq!(ngi.heap.word(OWNER + 0x194, 0x4eee6), LISTENER);
    assert_eq!(ngi.heap.word(OWNER + 0x19c, 0x4ef08), COMPONENT);
    assert_eq!(ngi.heap.word(OWNER + 0x184, 0x4eefd), renderer);

    ngi.terrain_buffers.settings_72c34[26] = 0;
    assert_eq!(ngi.delete_reflection_10050(&mut dx7), 0);
    assert_eq!(dx7.release_log.len(), calls);
    assert_eq!(ngi.terrain_view.reflection.owner_address, saved);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), second.refs);
    ngi.terrain_buffers.settings_72c34[26] = first.input[0];
    assert_eq!(ngi.delete_reflection_10050(&mut dx7), saved);
    assert_eq!(ngi.terrain_view.reflection_71f80, saved);
    assert_eq!(ngi.terrain_view.reflection.owner_address, 0);
    assert_eq!(ngi.terrain_view.reflection.component_address, 0);
    assert_eq!(ngi.heap.word(renderer + 4, 0x7d83), refs);
    assert_eq!(ngi.heap.word(sound + 0x50, 0xc914), sound_refs);
    assert_eq!(ngi.heap.word(sound + 0x6c, 0xd24f), LISTENER);
    assert_eq!(
        u32::from(ngi.heap.word(LISTENER + 0xc, 0xd0e0) == OWNER + 4),
        linked
    );
    assert_eq!(
        dx7.release_log[calls..],
        [[2, second_listener, 0, 0], [2, second_list, 0, 0]]
    );
    // Two freed blocks plus the two cleared addresses of the embedded pair.
    assert_eq!((dx7.release_log.len() - calls + 2) as u32, frees);
    expected.blocks.insert(OWNER, old.owner.to_vec());
    expected.blocks.insert(COMPONENT, old.component.to_vec());
    assert_eq!(ngi.heap, expected);
}

#[test]
#[ignore = "requires the GOG reflection camera capture (FPARKAN_S7M23_REFLECT)"]
fn reflection_init_matches_original_full() {
    let path = std::env::var_os("FPARKAN_S7M23_REFLECT").expect("reflection trace path");
    let trace = std::fs::read_to_string(path).expect("reflection trace");
    let (rows, end) = trace
        .trim_end()
        .rsplit_once('\n')
        .expect("trace terminator");
    assert_eq!(end, "OK 494");
    assert_eq!(check_reflection_vectors(rows.lines()), 494);
}
