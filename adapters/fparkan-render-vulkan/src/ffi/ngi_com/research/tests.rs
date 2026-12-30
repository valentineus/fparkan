use std::path::PathBuf;

use fparkan_x87::misload::factory::delete_scene_04cf0;

use crate::ffi::dx7_tests::started_textures;
use crate::ffi::NgiFiles;

use super::*;

const RESOURCE: &[u8] = br"MISSIONS\SCRIPTS\auto.trf";

#[test]
fn world_stop_keeps_the_live_queue_owner_until_release() {
    let (mut dx7, mut ngi) = started_textures();
    let initial = ngi.heap.clone();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let owner = ngi.heap.word(queue + 0xc, 0x144a5);
    assert_ne!(owner, 0);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    let head = ngi.heap.word(owner + 0x384c, 0x4f70);
    let log = dx7.release_log.len();

    assert_eq!(ngi.net_stop_4eb0(&mut dx7, owner), Ok(()));
    assert_eq!(dx7.release_log.len(), log);
    assert_eq!(ngi.heap.word(queue + 0xc, 0x144a5), owner);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    assert_eq!(ngi.heap.word(owner + 0x384c, 0x4f70), head);
    assert_eq!(ngi.heap.word(head, 0x4f76), head);
    let stopped = ngi.heap.clone();

    // Queue release invokes 4eb0 again through 4d90. A second stop must
    // preserve the registered owner and its nested sentinel.
    assert_eq!(ngi.net_stop_4eb0(&mut dx7, owner), Ok(()));
    assert_eq!(ngi.heap, stopped);
    assert_eq!(dx7.release_log.len(), log);
    ngi.close_world_queue_136b1(&mut dx7);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), 0);
    ngi.detach_net_4930(&mut dx7);
    assert_eq!(ngi.heap, initial);
}

#[test]
fn world_stop_reports_unsupported_external_calls_without_releasing_owner() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let owner = ngi.heap.word(queue + 0xc, 0x144a5);
    let log = dx7.release_log.len();
    for (offset, value, expected) in [(0, 0, 0x144a5), (0x39ec, 1, 0x4ec7), (0x3858, 0, 0x6d58)] {
        let original = ngi.heap.word(owner + offset, 0);
        ngi.heap.set_word(owner + offset, value, 0);
        assert_eq!(ngi.net_stop_4eb0(&mut dx7, owner), Err(expected));
        assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
        assert_eq!(ngi.heap.word(queue + 0xc, 0x144a5), owner);
        assert_eq!(dx7.release_log.len(), log);
        ngi.heap.set_word(owner + offset, original, 0);
    }
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}

#[test]
fn world_release_preserves_owner_at_unavailable_interface_boundaries() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let owner = ngi.heap.word(queue + 0xc, 0x5578);
    let original_interface = ngi.heap.word(owner + 0x39ec, 0);
    let log = dx7.release_log.len();
    const PLAY: u32 = 0x0300_0000;
    const TABLE: u32 = 0x0300_1000;
    assert!(!ngi.heap.mapped(PLAY));
    assert!(!ngi.heap.mapped(TABLE + 0xcc));

    ngi.heap.set_word(owner + 0x39ec, 1, 0);
    assert_eq!(ngi.net_release_4d90(&mut dx7, owner), Err(0x4ec7));
    assert_eq!(ngi.heap.word(queue + 0xc, 0), owner);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    assert_eq!(dx7.release_log.len(), log);

    ngi.heap.map_module(PLAY, Arc::from(TABLE.to_le_bytes()));
    ngi.heap.set_word(owner + 0x39ec, PLAY, 0);
    assert_eq!(ngi.net_stop_4eb0(&mut dx7, owner), Err(0x4ece));
    assert_eq!(ngi.net_release_4d90(&mut dx7, owner), Err(0x4ece));

    // A mapped nonzero target still needs a native host.
    ngi.heap
        .map_module(TABLE + 0xcc, Arc::from(1u32.to_le_bytes()));
    assert_eq!(ngi.net_release_4d90(&mut dx7, owner), Err(0x4ece));
    assert_eq!(ngi.heap.word(queue + 0xc, 0), owner);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    assert_eq!(dx7.release_log.len(), log);
    ngi.heap.set_word(owner + 0x39ec, original_interface, 0);
    ngi.heap.modules.remove(&PLAY).unwrap();
    ngi.heap.modules.remove(&(TABLE + 0xcc)).unwrap();
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}

#[test]
fn world_stop_keeps_service_flag_when_active_service_is_unavailable() {
    let (mut dx7, mut ngi) = started_textures();
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let queue = ngi.world_queue_79516c;
    let owner = ngi.heap.word(queue + 0xc, 0);
    let flags = ngi.heap.word(owner + 0x20, 0);
    let player = ngi.heap.word(owner + 0x3840, 0);
    ngi.heap
        .set_word(owner + 0x20, (flags & 0xff00_00ff) | 0x100, 0);
    ngi.heap.set_word(owner + 0x3840, 0, 0);
    assert_eq!(ngi.net_stop_4eb0(&mut dx7, owner), Err(0x5a51));
    assert_eq!(ngi.heap.byte(owner + 0x22, 0), 1);
    assert_eq!(ngi.heap.word(queue + 0xc, 0), owner);
    assert_eq!(ngi.net_get_78c0(&mut dx7, 0), owner);
    ngi.heap.set_word(owner + 0x20, flags, 0);
    ngi.heap.set_word(owner + 0x3840, player, 0);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}

struct AutoDemoFiles(PathBuf);

impl NgiFiles for AutoDemoFiles {
    fn read(&self, name: &[u8]) -> Option<Arc<[u8]>> {
        if name.eq_ignore_ascii_case(RESOURCE) {
            Some(Arc::from(
                std::fs::read(self.0.join("MISSIONS/SCRIPTS/auto.trf")).unwrap(),
            ))
        } else {
            None
        }
    }

    fn attributes(&self, name: &[u8]) -> Option<u32> {
        (name.eq_ignore_ascii_case(RESOURCE) && self.0.join("MISSIONS/SCRIPTS/auto.trf").is_file())
            .then_some(0x20)
    }
}

#[test]
#[ignore = "requires the original GOG Comp.ini and MISSIONS/SCRIPTS/auto.trf"]
fn offline_research_factory_uses_the_ngi_resource_lifecycle() {
    let install = std::env::var_os("FPARKAN_GOG_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\GOG Games\Parkan - Iron Strategy"));
    let (mut dx7, mut ngi) = started_textures();
    ngi.load_components_13f9c([0; 36], |name| {
        assert_eq!(name, b"Comp.ini");
        Some(Arc::from(std::fs::read(install.join("Comp.ini")).unwrap()))
    })
    .unwrap();
    dx7.set_files(Arc::new(AutoDemoFiles(install)));
    ngi.init_world_queue_13ec8(&mut dx7).unwrap();
    let image = ngi.components.rows_666b8[7][1];
    let queue = ngi.queue_7951f0;
    assert_eq!(world_queue_mode_33e8(&ngi.heap, 1, queue), Ok(u32::MAX));
    const PATH: u32 = 0x1010_3a00;
    ngi.heap
        .map_module(PATH, Arc::from(&b"MISSIONS\\SCRIPTS\\auto.trf\0"[..]));
    let resources = ngi.res_files.clone();
    let blocks = ngi.heap.blocks.clone();
    let views = ngi.heap.views.clone();
    let mut stack = X87Stack::EMPTY;
    let mut opened = Vec::new();
    for _ in 0..2 {
        let scene = ngi
            .load_research_025f0(&mut dx7, &mut stack, [0, PATH, 0, 0])
            .unwrap();
        assert_ne!(scene, 0);
        let trf = ngi.heap.word(scene + 0x130, 0);
        assert_eq!(ngi.heap.word(trf + 4, 0), scene);
        let library = ngi.heap.word(trf + 0xc, 0);
        assert_eq!(library, ngi.res_files.head);
        assert_eq!(ngi.heap.word(library + 4, 0), 12);
        opened.push((scene, trf));
    }
    assert_ne!(opened[0].1, opened[1].1);
    let shared_library = ngi.res_files.head;
    let view = ngi.heap.word(shared_library + 8, 0);
    assert_eq!(ngi.heap.word(shared_library + 0x14, 0), 2);
    assert_eq!(ngi.heap.views[&view].len(), 74776);

    let mut io = ResearchIo {
        dx7: &mut dx7,
        files: &mut ngi.res_files,
        documents: &mut ngi.documents,
        ctor: &ngi.data,
        queue_count: ngi.queue_count_7951d0,
        queue,
    };
    for (scene, trf) in opened.into_iter().rev() {
        assert_eq!(
            delete_scene_04cf0(&mut ngi.heap, &mut io, image, scene),
            Ok(0)
        );
        assert!(!ngi.heap.mapped(scene));
        assert!(!ngi.heap.mapped(trf));
    }
    assert_eq!(ngi.res_files, resources);
    assert_eq!(ngi.heap.blocks, blocks);
    assert_eq!(ngi.heap.views, views);
    ngi.close_world_queue_136b1(&mut dx7);
    ngi.detach_net_4930(&mut dx7);
}
