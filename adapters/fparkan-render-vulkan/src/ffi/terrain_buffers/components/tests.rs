use super::*;
use crate::ffi::dx7_tests::{
    open_terrain_shade_for_test, release_terrain_shade_for_test, started_textures,
};
use crate::ffi::terrain_buffers::shade::load_shade_shader_27d48;
use fparkan_x87::ngi32::driver::{delete_block, new_block};

const SHADE_FIELDS: [u32; 16] = [
    0x15f8, 0x15fc, 0xcc0, 0xcc4, 0xcc8, 0x1644, 0x1648, 0x164c, 0x1650, 0x1654, 0x1658, 0x165c,
    0x1660, 0x1664, 0x1668, 0x166c,
];

fn words(text: &str) -> Vec<u32> {
    text.split_whitespace()
        .map(|word| u32::from_str_radix(word, 16).unwrap())
        .collect()
}

#[test]
fn world_components_load_on_win32_boundaries() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.attach_terrain_e820(&mut dx7);
    let cw = ngi.control_word;
    let settings = std::array::from_fn(|i| i as u32);
    ngi.load_components_13f9c(settings, |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(
            &b"// text\r\n6 TeRrAiN.dLl CreateShader\x1aX"[..],
        ))
    })
    .unwrap();
    assert_eq!(ngi.components.count_795284, 1);
    assert_eq!(
        ngi.components.rows_666b8[0],
        [6, TERRAIN, 0, TERRAIN + 0x2d130]
    );
    assert_eq!(ngi.terrain_buffers.settings_72c34, settings);
    assert_eq!(ngi.control_word, cw);
    assert_eq!(ngi.components.last_795288, 0);
    assert_eq!(ngi.component_refs, [1, 0, 0]);

    let error = ngi.load_components_13f9c(settings, |_| None).unwrap_err();
    assert!(error.contains("Component Address File not found."));
    assert_eq!(ngi.components.count_795284, 1);
    assert_eq!(ngi.component_refs, [1, 0, 0]);
    let error = ngi
        .load_components_13f9c(settings, |_| {
            Some(Arc::from(&b"6 unknown.dll CreateShader"[..]))
        })
        .unwrap_err();
    assert!(error.contains("LoadComponentAddr: DLL not found."));
    assert_eq!(ngi.component_refs, [1, 0, 0]);
    let error = ngi
        .load_components_13f9c(settings, |_| {
            Some(Arc::from(&b"6 terrain.dll createshader"[..]))
        })
        .unwrap_err();
    assert!(error.contains("LoadComponentAddr: Function <createshader> in DLL not found."));
    assert_eq!(ngi.component_refs, [2, 0, 0]);

    ngi.load_components_13f9c(settings, |_| {
        Some(Arc::from(&b"7 terrain.dll GetShade"[..]))
    })
    .unwrap();
    assert_eq!(ngi.component_refs, [3, 0, 0]);
    ngi.components.last_795288 = 0x1357_2468;
    assert_eq!(ngi.load_shader_14980(&mut dx7, &mut None), 0);
    assert_eq!(ngi.components.last_795288, 0x1357_2468);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 0);
    let error = ngi.world_shader_1411c(&mut dx7).unwrap_err();
    assert!(error.contains("0x1410a") && error.contains("0x14129"));
    assert_eq!(ngi.components.last_795288, 0x1357_2468);
    ngi.detach_terrain_e820(&mut dx7);
}

// GOG World3D.dll SHA-256 17e4a3089b2583a8cf2356c9db0390b1aba138356a09130d79b4e7e4791da61e.
// Terrain.dll SHA-256 af87d1b2e728a0be73c52be3b44cc196ab46da7799f25a15d40f8c9b0b425ead.
// Вызовы Terrain 0x27d48, 0x1e8d0 через World3D 0x14980.
#[test]
fn terrain_shader_chain_matches_original_vectors() {
    let (mut dx7, mut ngi) = started_textures();
    let initial_heap = ngi.heap.clone();
    let initial_objects = dx7.live_objects();
    let renderer = ngi.drivers.renderer;
    let refs = ngi.heap.word(renderer.wrapping_add(4), 0x1e8e2);
    ngi.attach_terrain_e820(&mut dx7);
    ngi.load_components_13f9c([0; 36], |_| {
        Some(Arc::from(&b"6 terrain.dll CreateShader"[..]))
    })
    .unwrap();
    let shade = new_block(&mut ngi.heap, &mut dx7, 0x1950, 0x27720);
    dx7.queue_news([0x3141_0000]);
    let mut shade_calls = 0;
    let mut primitive_calls = 0;
    for line in CHAIN_VECTORS.lines() {
        let (kind, fields) = line.split_once(' ').unwrap();
        let row = words(fields);
        let k = row[0];
        match kind {
            "C" => {
                assert_eq!(row.len(), 34);
                assert_eq!(k, shade_calls);
                shade_calls += 1;
                ngi.heap.blocks.get_mut(&shade).unwrap().fill(0xbcbc_bcbc);
                ngi.terrain_buffers.settings_72c34 = std::array::from_fn(|j| {
                    if matches!(j, 1 | 2) {
                        (k >> (j - 1)) & 1
                    } else {
                        k * 0x10000 + j as u32 * 37 + 19
                    }
                });
                let (eax, edx) = load_shade_shader_27d48(&mut ngi, &mut dx7, shade, Some(row[1]));
                assert_eq!((eax, edx), (row[3], row[4]), "C {k}: registers");
                assert_eq!(
                    ngi.heap.word(shade + 0xbd0, 0x27d63),
                    row[2],
                    "C {k}: CShade interface"
                );
                assert_eq!(ngi.components.last_795288, row[5], "C {k}: last component");
                let object = row[2] - 4;
                assert_eq!(
                    ngi.terrain_buffers.shader.object_72068, object,
                    "C {k}: singleton"
                );
                assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
                let actual = SHADE_FIELDS.map(|offset| ngi.heap.word(shade + offset, 0x2a6f0));
                assert_eq!(actual, row[6..22], "C {k}: settings");
                let record = &ngi.heap.blocks[&object][0x38 / 4..0x68 / 4];
                assert_eq!(record, &row[22..34], "C {k}: shader record");
                assert_eq!(
                    ngi.heap.blocks.len(),
                    initial_heap.blocks.len() + 6,
                    "C {k}: shader allocations"
                );
            }
            "P" => {
                assert_eq!(row.len(), 16);
                assert_eq!(k, primitive_calls);
                primitive_calls += 1;
                let owner = new_block(&mut ngi.heap, &mut dx7, 0x24, 0x1e8d0);
                for (j, word) in ngi
                    .heap
                    .blocks
                    .get_mut(&owner)
                    .unwrap()
                    .iter_mut()
                    .enumerate()
                {
                    *word = row[2].wrapping_add(0x1101 * j as u32);
                }
                ngi.terrain_buffers.shader_71dbc = 0xf1f2_f3f4;
                ngi.terrain_buffers.renderer_71db8 = 0xdce1_9000;
                ngi.components.last_795288 = 0x8924_0000;
                let h = if row[1] == 0 { 0 } else { renderer };
                ngi.drivers.renderer = h;
                assert_eq!(
                    ngi.create_primitive_1e8d0(&mut dx7, owner),
                    owner,
                    "P {k}: EAX"
                );
                ngi.drivers.renderer = renderer;
                let mut expected = row[7..16].to_vec();
                expected[1] = h;
                assert_eq!(ngi.heap.blocks[&owner], expected, "P {k}: owner words");
                assert_eq!(
                    ngi.terrain_buffers.renderer_71db8,
                    if row[4] == 0 { 0 } else { renderer },
                    "P {k}: renderer global"
                );
                assert_eq!(
                    ngi.terrain_buffers.shader_71dbc, row[5],
                    "P {k}: shader global"
                );
                assert_eq!(ngi.components.last_795288, row[6], "P {k}: last component");
                assert_eq!(
                    ngi.heap.word(renderer + 4, 0x1e8e2),
                    refs + u32::from(h != 0),
                    "P {k}: renderer refs"
                );
                if h != 0 {
                    assert_eq!(ngi.release_terrain_renderer(&mut dx7, h), refs);
                }
                delete_block(&mut ngi.heap, &mut dx7, owner, 0x2840a);
            }
            _ => panic!("unknown chain vector {kind}"),
        }
    }
    assert_eq!((shade_calls, primitive_calls), (4, 3));
    delete_block(&mut ngi.heap, &mut dx7, shade, 0x28877);
    assert_eq!(ngi.heap.blocks.len(), initial_heap.blocks.len() + 5);
    ngi.detach_terrain_e820(&mut dx7);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, 0x3141_0000);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 0);
    assert_eq!(ngi.heap, initial_heap);
    assert_eq!(dx7.live_objects(), initial_objects);
}

#[test]
#[ignore = "requires GOG Comp.ini and the original World3D shader trace"]
fn terrain_shader_live_matches_original() {
    let path = std::env::var_os("FPARKAN_WORLD_SHADER_LIVE").expect("FPARKAN_WORLD_SHADER_LIVE");
    let row = words(&std::fs::read_to_string(path).unwrap());
    assert_eq!(row.len(), 96);
    let root =
        std::path::PathBuf::from(std::env::var_os("FPARKAN_GAME_ROOT").expect("FPARKAN_GAME_ROOT"));
    let (mut dx7, mut ngi) = started_textures();
    let heap_before = ngi.heap.clone();
    let objects_before = dx7.live_objects();
    let renderer = ngi.drivers.renderer;
    let refs_before = ngi.heap.word(renderer + 4, 0x14059);
    ngi.attach_terrain_e820(&mut dx7);
    ngi.load_components_13f9c(row[32..68].try_into().unwrap(), |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(std::fs::read(root.join("Comp.ini")).unwrap()))
    })
    .unwrap();
    assert_eq!(ngi.components.count_795284, 8);
    assert_eq!(ngi.components.rows_666b8[..8].as_flattened(), &row[..32]);
    assert_eq!(ngi.control_word, 0x007f);
    assert_eq!(ngi.components.last_795288, 0);
    ngi.init_game_technique_13e90().unwrap();
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 0);
    let shade = open_terrain_shade_for_test(&mut ngi, &mut dx7);
    let object = ngi.terrain_buffers.shader.object_72068;
    let interface = object + 4;
    // Техника удерживает одну ссылку, CShade — 39 (1 CShade, 2 буфера и 36 слоёв).
    let refs_after_open = ngi.heap.word(renderer + 4, 0x27eae);
    assert_eq!(refs_after_open, refs_before + 1 + 39);
    ngi.world_shader_1411c(&mut dx7).unwrap();
    assert_eq!(ngi.heap.word(renderer + 4, 0x14135), refs_after_open);
    assert_eq!(ngi.heap.word(shade + 0xbd0, 0x27d63), interface);
    assert_eq!(ngi.terrain_buffers.shader_71dbc, interface);
    assert_eq!(ngi.world_shader_795174, interface);
    assert_eq!(ngi.components.last_795288, object);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
    assert_eq!(ngi.heap.word(object, 0x14129), 0x100652a4);
    let sizes = [0x20, 0x14, 0x08].map(|offset| {
        let allocation = ngi.heap.word(object + offset, 0x2d1b0);
        (ngi.heap.blocks[&allocation].len() * 4) as u32
    });
    assert_eq!(sizes, row[68..71]);
    assert_eq!(&ngi.heap.blocks[&object][0x3c / 4..0x60 / 4], &row[71..80]);
    let settings = SHADE_FIELDS.map(|offset| ngi.heap.word(shade + offset, 0x2a6f0));
    assert_eq!(settings, row[80..96]);

    let aligned = ngi.heap.word(object + 0x2c, 0x2d34b);
    let shader_blocks = [
        object,
        ngi.heap.word(object + 8, 0x2d37e),
        ngi.heap.word(object + 0x14, 0x2d36e),
        ngi.heap.word(object + 0x20, 0x2d35e),
        ngi.heap.word(aligned - 4, 0x2d352),
    ];
    // CShade creates Terrain World before World3D gets the owning reference.
    // The two image regions survive both the object and the shader.
    let world = ngi.heap.word(shade + 0xca0, 0x27dea);
    let storage = ngi.heap.word(world + 0x88, 0x16701);
    assert_ne!(storage, 0);
    assert_eq!(ngi.world_7951a4, 0);
    ngi.acquire_terrain_world_14198(&mut dx7);
    assert_eq!(ngi.world_7951a4, world);
    let slot = TERRAIN + 0x71a80;
    let mut after_close = heap_before.clone();
    let methods: Vec<u8> = [TERRAIN + 0x16780, TERRAIN + 0x167d0]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    after_close.map_module(TERRAIN + 0x64628, Arc::from(methods));
    assert!(after_close.blocks.insert(slot, vec![world, 0]).is_none());
    let mut heap_with_shader = after_close.clone();
    for address in shader_blocks {
        assert!(heap_with_shader
            .blocks
            .insert(address, ngi.heap.blocks[&address].clone())
            .is_none());
    }
    assert_eq!(heap_with_shader.blocks.len(), after_close.blocks.len() + 5);
    let mut with_world = heap_with_shader.clone();
    with_world.set_word(slot + 4, 1, 0x1673e);
    for address in [world, storage] {
        assert!(with_world
            .blocks
            .insert(address, ngi.heap.blocks[&address].clone())
            .is_none());
    }
    release_terrain_shade_for_test(&mut ngi, &mut dx7, shade);
    assert_eq!(ngi.heap.word(renderer + 4, 0x28440), refs_before + 1);
    assert_eq!(ngi.close_game_renderer_13680(&mut dx7), refs_before);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, object);
    assert_eq!(ngi.heap, with_world);
    assert_eq!(dx7.live_objects(), objects_before);
    assert_eq!(ngi.component_refs, [5, 2, 1]);
    let mut material_refs = 0x1234_5678;
    ngi.word_795238 = 0x4567_2311;
    ngi.window_795168 = dx7.window();
    assert_ne!(ngi.window_795168, 0);
    let mut expected_components = ngi.components.clone();
    for row in &mut expected_components.rows_666b8[..8] {
        row[1] = 0;
    }
    expected_components.count_795284 = 0;
    let releases = dx7.release_log.len();
    ngi.close_terrain_world_144fa(&mut dx7);
    assert_eq!(
        &dx7.release_log[releases..],
        &[[2, storage, 0, 0], [2, world, 0, 0]]
    );
    assert_eq!(ngi.world_7951a4, 0);
    assert_eq!(ngi.heap, heap_with_shader);
    assert_eq!(ngi.close_components_14503(&mut material_refs), 0x1234_5678);
    assert_eq!(
        (ngi.word_795238, ngi.window_795168, material_refs),
        (0, 0, 0)
    );
    assert_eq!(ngi.component_refs, [0; 3]);
    assert_eq!(ngi.components, expected_components);
    assert_eq!(ngi.world_shader_795174, interface);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, object);
    assert_eq!(ngi.heap, heap_with_shader);
    assert_eq!(dx7.live_objects(), objects_before);
    ngi.detach_terrain_e820(&mut dx7);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 0);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, object);
    assert_eq!(ngi.heap, after_close);
    assert_eq!(dx7.live_objects(), objects_before);
    println!("matched 8 live component rows and 4 shader queries");
}

// GOG World3D.dll RVA 0x13e90 @0x140df..0x14148, s7m4-direct.cpp.
#[test]
fn world_shader_direct_matches_original() {
    let (mut dx7, mut ngi) = started_textures();
    let initial_heap = ngi.heap.clone();
    let initial_objects = dx7.live_objects();
    ngi.attach_terrain_e820(&mut dx7);
    dx7.queue_news([0x3141_0000]);
    let mut count_vectors = 0;
    for line in DIRECT_VECTORS.lines() {
        let (kind, fields) = line.split_once(' ').unwrap();
        assert_eq!(kind, "D");
        let [count, mask, success, eax, ecx, errors, msg, last, interface]: [u32; 9] =
            words(fields).try_into().unwrap();
        let label = format!("count={count:#x} mask={mask:#x}");
        ngi.components.count_795284 = count;
        ngi.components.last_795288 = 0x7654_3210;
        ngi.world_shader_795174 = 0x9876_5432;
        let mut found = false;
        for (j, row) in ngi.components.rows_666b8[..8].iter_mut().enumerate() {
            let hit = mask & (1 << j) != 0;
            row[0] = if hit { 6 } else { 0x80 + j as u32 };
            row[3] = if found { 0 } else { TERRAIN + 0x2d130 };
            found |= hit;
        }
        let before_rows = ngi.components.rows_666b8;
        let before_heap = ngi.heap.clone();
        let before_object = ngi.terrain_buffers.shader.object_72068;
        let before_created = ngi.terrain_buffers.shader.created_7206c;
        let result = ngi.world_shader_1411c(&mut dx7);
        assert_eq!(result.is_ok(), success != 0, "{label}: result {result:?}");
        assert_eq!(ngi.components.last_795288, last, "{label}: last");
        assert_eq!(ngi.world_shader_795174, interface, "{label}: interface");
        assert_eq!(ngi.components.count_795284, count, "{label}: count");
        assert_eq!(
            ngi.components.rows_666b8, before_rows,
            "{label}: component rows"
        );

        // EAX/ECX — регистры оригинала на границе участка. При ошибке
        // обвязка останавливается перед чтением [0] @14129, EAX содержит
        // результат диагностического вызова, ECX равен нулю.
        if success != 0 {
            assert_eq!(
                (eax, ecx, errors, msg),
                (1, 0x795174, 0, 0),
                "{label}: captured success boundary"
            );
            assert_eq!(ngi.terrain_buffers.shader.created_7206c, 1);
            assert_eq!(ngi.terrain_buffers.shader.object_72068, last);
            assert_eq!(ngi.heap.blocks.len(), initial_heap.blocks.len() + 5);
        } else {
            let error = result.unwrap_err();
            assert!(
                error.contains("0x1410a")
                    && error.contains("LoadComponent: Component ID not found.")
                    && error.contains("0x14129"),
                "{label}: {error}"
            );
            assert_eq!(
                (eax, ecx, errors, msg),
                (0xfedc_ba90, 0, 1, 0x23afc),
                "{label}: captured failure boundary"
            );
            assert_eq!(ngi.terrain_buffers.shader.created_7206c, before_created);
            assert_eq!(ngi.terrain_buffers.shader.object_72068, before_object);
        }
        if before_created != 0 || success == 0 {
            assert_eq!(ngi.heap, before_heap, "{label}: no reallocation");
            assert_eq!(ngi.terrain_buffers.shader.object_72068, before_object);
        }
        assert_eq!(
            dx7.live_objects(),
            initial_objects,
            "{label}: COM references"
        );
        count_vectors += 1;
    }
    assert_eq!(count_vectors, 7);
    ngi.detach_terrain_e820(&mut dx7);
    assert_eq!(ngi.terrain_buffers.shader.created_7206c, 0);
    assert_eq!(ngi.terrain_buffers.shader.object_72068, 0x3141_0000);
    assert_eq!(ngi.heap, initial_heap);
    assert_eq!(dx7.live_objects(), initial_objects);
}

const CHAIN_VECTORS: &str = "\
C 0 f1f2f3f4 31410004 000003d5 0000041f 31410000 00000160 0000023e 000000a7 00000082 000003b0 0000013b 00000116 00000219 000001aa 00000185 00000288 00000263 000003fa 0000041f 000003d5 00000469 100647e4 00000000 00000640 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d\n\
C 1 98765432 31410004 000103d5 0001041f 31410000 00010160 0001023e 000100a7 00010082 000103b0 0001013b 00010116 00010219 000101aa 00010185 00010288 00010263 000103fa 0001041f 000103d5 00010469 100647e4 00000000 98765438 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d\n\
C 2 aaccff63 31410004 000203d5 0002041f 31410000 00020160 0002023e 000200a7 00020082 000203b0 0002013b 00020116 00020219 000201aa 00020185 00020288 00020263 000203fa 0002041f 000203d5 00020469 100647e4 00000000 aaccff64 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d\n\
C 3 55aa00cc 31410004 000303d5 0003041f 31410000 00030160 0003023e 000300a7 00030082 000303b0 0003013b 00030116 00030219 000301aa 00030185 00030288 00030263 000303fa 0003041f 000303d5 00030469 100647e4 00000000 55aa00cc 42c80000 00000001 3e4ccccd 3e4ccccd 3e4ccccd 10057f1f 00000000 baadf00d baadf00d\n\
P 0 31900000 baadf00d 0 31900000 31410004 31410000 10064df0 31900000 baae120f baae2310 baae3411 baae4512 baae5613 baae6714 baae7800\n\
P 1 00000000 ffff0001 1 00000000 31410004 31410000 10064df0 00000000 ffff2203 ffff3304 ffff4405 ffff5506 ffff6607 ffff7708 ffff8800\n\
P 2 ffffffff 01000000 0 ffffffff 31410004 31410000 10064df0 ffffffff 01002202 01003303 01004404 01005505 01006606 01007707 01008800";

const DIRECT_VECTORS: &str = "\
D 8 40 1 1 795174 0 0 31410000 31410004\n\
D 8 90 1 1 795174 0 0 31410000 31410004\n\
D 1 1 1 1 795174 0 0 31410000 31410004\n\
D ffffffff 0 1 1 795174 0 0 31410000 31410004\n\
D 0 1 0 fedcba90 0 1 23afc 76543210 98765432\n\
D 8 0 0 fedcba90 0 1 23afc 76543210 98765432\n\
D 6 40 0 fedcba90 0 1 23afc 76543210 98765432";
