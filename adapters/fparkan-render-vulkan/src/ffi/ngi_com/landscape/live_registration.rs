//! Terrain registration and unregistration use the live Ngi queue.
//! Fresh registration clears the ID and supplies a null outer at +0xeb14.
//! Unregistration here is limited to class 1.

use fparkan_world::registry::dispatch::{
    Registration, RegistrationHost, RegistryCalls, RegistryStorage, UnregistrationHost,
};
use fparkan_world::registry::registration::{
    register_object_live_55f0, unregister_object_live_5ea0,
};
use fparkan_x87::terrain::scene::{object_id_55240, set_object_id_55250};

use super::{landscape_kind, query_scene_10680, Ngi};

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CountObservation {
    Query {
        queue: u32,
        scene: u32,
        count: u32,
    },
    Read {
        queue: u32,
        count: u32,
    },
    Write {
        queue: u32,
        count: u32,
    },
    Unregister {
        stage: UnregisterStage,
        queue: u32,
        scene: u32,
        slot: u32,
        auxiliary: u32,
        stamp: u32,
        class_count: u32,
        count: u32,
    },
}

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UnregisterStage {
    Clock,
    Count,
}

#[cfg(test)]
std::thread_local! {
    static COUNT_OBSERVATIONS: std::cell::RefCell<Vec<CountObservation>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn observe_count(observation: CountObservation) {
    COUNT_OBSERVATIONS.with(|events| events.borrow_mut().push(observation));
}

#[cfg(test)]
pub(super) fn take_count_observations() -> Vec<CountObservation> {
    COUNT_OBSERVATIONS.with(|events| std::mem::take(&mut *events.borrow_mut()))
}

struct TerrainRegistration<'a> {
    ngi: &'a mut Ngi,
    queue: u32,
    scene: u32,
    clock_ms: Option<u64>,
    error: Option<u32>,
}

pub(super) fn register_terrain_55f0(
    ngi: &mut Ngi,
    queue: u32,
    scene: u32,
    stem: &[u8],
    clock_ms: u64,
) -> Result<(), String> {
    let mut host = TerrainRegistration {
        ngi,
        queue,
        scene,
        clock_ms: Some(clock_ms),
        error: None,
    };
    // The caller has just cleared the scene ID. This excludes the explicit
    // collision branch, which would require the general scene deletion host.
    assert_eq!(
        host.object_id(scene),
        0,
        "World3D.dll RVA 0x560c: expected fresh Terrain"
    );
    let result = register_object_live_55f0(
        &mut host,
        Registration {
            scene,
            player: 0,
            name1: None,
            name2: Some(stem),
            flags: 1,
        },
    );
    if result == 0 {
        return Err(match host.error {
            Some(message) => format!(
                "World3D.dll RVA 0x83d8: 0x55f0 failed at 0x28e0 for message {message:#010x}"
            ),
            None => "World3D.dll RVA 0x83d8: 0x55f0 failed without calling 0x28e0".into(),
        });
    }
    Ok(())
}

impl RegistryStorage for TerrainRegistration<'_> {
    fn groups(&self) -> &[u32] {
        &self.ngi.groups_1554a8
    }
    fn groups_mut(&mut self) -> &mut [u32] {
        &mut self.ngi.groups_1554a8
    }
    fn classes(&self) -> &[u32] {
        &self.ngi.classes_3a758
    }
    fn classes_mut(&mut self) -> &mut [u32] {
        &mut self.ngi.classes_3a758
    }
    fn object_count(&mut self) -> u32 {
        let count = self.ngi.heap.word(self.queue.wrapping_add(4), 0x5a14);
        #[cfg(test)]
        if self.clock_ms.is_some() {
            observe_count(CountObservation::Read {
                queue: self.queue,
                count,
            });
        } else {
            self.observe_unregister(UnregisterStage::Count);
        }
        count
    }
    fn set_object_count(&mut self, count: u32) {
        self.ngi
            .heap
            .set_word(self.queue.wrapping_add(4), count, 0x5a19);
        #[cfg(test)]
        observe_count(CountObservation::Write {
            queue: self.queue,
            count: self.ngi.heap.word(self.queue.wrapping_add(4), 0x5a19),
        });
    }
}

impl RegistryCalls for TerrainRegistration<'_> {
    fn object_id(&mut self, scene: u32) -> u32 {
        assert_eq!(scene, self.scene);
        let base = scene.wrapping_sub(4);
        object_id_55240(
            self.ngi.heap.blocks[&base][1..0x134 / 4]
                .try_into()
                .unwrap(),
        )
    }
    fn query(&mut self, scene: u32, iid: u32, output: &mut u32) -> u32 {
        assert_eq!((scene, iid), (self.scene, 0x18));
        assert_eq!(self.ngi.heap.word(scene.wrapping_add(0x270), 0x10680), 0);
        let result = query_scene_10680(&self.ngi.heap, scene, iid, output, |_, _, _| {
            unreachable!("checked null Terrain outer")
        });
        #[cfg(test)]
        observe_count(CountObservation::Query {
            queue: self.queue,
            scene,
            count: self.ngi.heap.word(self.queue.wrapping_add(4), 0x5a19),
        });
        result
    }
    fn format(&mut self, _: u32, format: u32, _: &[u32]) -> u32 {
        if format == 0x100238b8 {
            panic!("World3D.dll RVA 0x5f20: unsupported format {format:#x}");
        }
        unreachable!("fresh Terrain cannot have an explicit-ID collision")
    }
    fn error(&mut self, message: u32, _: u32) -> u32 {
        self.error = Some(message);
        0
    }
}

impl RegistrationHost for TerrainRegistration<'_> {
    fn clock_ms(&mut self) -> u64 {
        self.clock_ms.expect("registration requires a clock sample")
    }
    fn camera_flag(&mut self) -> u8 {
        0
    }
    fn reserved_byte(&mut self, _: u32) -> u8 {
        unreachable!("Terrain is not a camera")
    }
    fn kind(&mut self, scene: u32) -> u32 {
        assert_eq!(scene, self.scene);
        assert_eq!(self.ngi.heap.word(scene, 0x5835), 0x10064474);
        landscape_kind()
    }
    fn set_id(&mut self, scene: u32, id: u32) -> u32 {
        assert_eq!(scene, self.scene);
        let base = scene.wrapping_sub(4);
        let node = (&mut self.ngi.heap.blocks.get_mut(&base).unwrap()[1..0x134 / 4])
            .try_into()
            .unwrap();
        set_object_id_55250(node, scene, id)
    }
    fn property(&mut self, _: u32, _: u32, _: &mut u32) -> u32 {
        unreachable!("fresh Terrain cannot require collision properties")
    }
    fn read_word(&mut self, address: u32) -> u32 {
        self.ngi.heap.word(address, 0x56d8)
    }
    fn delete(&mut self, _: u32, _: u32) -> u32 {
        unreachable!("fresh Terrain cannot require collision deletion")
    }
}

#[cfg(test)]
impl TerrainRegistration<'_> {
    fn observe_unregister(&self, stage: UnregisterStage) {
        use super::{AUX_WORD, GROUP_WORDS, STAMP_WORD};
        let id = self.ngi.heap.word(self.scene.wrapping_add(0x120), 0x55240);
        let group = ((id >> 16) & 255) as usize * GROUP_WORDS;
        let index = (id & 0xffff) as usize;
        observe_count(CountObservation::Unregister {
            stage,
            queue: self.queue,
            scene: self.scene,
            slot: self.ngi.groups_1554a8[group + index],
            auxiliary: self.ngi.groups_1554a8[group + AUX_WORD + index],
            stamp: self.ngi.groups_1554a8[group + STAMP_WORD + index],
            class_count: self.ngi.classes_3a758[3001],
            count: self.ngi.heap.word(self.queue.wrapping_add(4), 0x6062),
        });
    }
}

pub(super) fn unregister_terrain_5ea0(ngi: &mut Ngi, queue: u32, scene: u32) -> u32 {
    let mut host = TerrainRegistration {
        ngi,
        queue,
        scene,
        clock_ms: None,
        error: None,
    };
    let id = host.object_id(scene);
    if id != 0 {
        assert_eq!(
            (id >> 24) & 15,
            1,
            "World3D.dll RVA 0x5ead: expected Terrain ID"
        );
    }
    let result = unregister_object_live_5ea0(&mut host, queue, scene);
    if let Some(message) = host.error {
        panic!("World3D.dll RVA 0x8887: 0x5ea0 called 0x28e0 for message {message:#010x}");
    }
    result
}

impl UnregistrationHost for TerrainRegistration<'_> {
    fn game_ms(&mut self) -> u32 {
        #[cfg(test)]
        self.observe_unregister(UnregisterStage::Clock);
        self.ngi.game_ms_32a38
    }
    fn landscape(&mut self, queue: u32) -> u32 {
        unreachable!("World3D.dll RVA 0x5f93: unsupported queue call for {queue:#x}")
    }
    fn remove(&mut self, interface: u32, scene: u32) -> u32 {
        unreachable!(
            "World3D.dll RVA 0x5fc2: unsupported removal of {scene:#x} from {interface:#x}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi::dx7_tests::started_textures;
    use fparkan_world::registry::{FLAGS_WORD, GROUP_WORDS, LIMIT_WORD};

    #[test]
    fn fresh_terrain_registration_updates_the_live_queue() {
        let (_, mut ngi) = started_textures();
        let queue = 0x5ffb0000;
        let base = 0x5ffc0000;
        let scene = base + 4;
        assert!(!ngi.heap.mapped(queue) && !ngi.heap.mapped(base));
        ngi.heap.blocks.insert(queue, vec![0; 5]);
        ngi.heap.blocks.insert(base, vec![0; 0x7d40 / 4]);
        ngi.heap.set_word(base, 0x100644d0, 0);
        ngi.heap.set_word(scene, 0x10064474, 0);
        ngi.heap.set_word(queue + 4, 7, 0);
        ngi.groups_1554a8.resize(8 * GROUP_WORDS, 0);
        ngi.classes_3a758.resize(15 * 3001, 0);

        register_terrain_55f0(&mut ngi, queue, scene, b"land", 30_001).unwrap();

        assert_eq!(ngi.heap.word(queue + 4, 0), 8);
        assert_eq!(ngi.heap.word(scene + 0x120, 0), 0x11000000);
        assert_eq!(ngi.groups_1554a8[0], scene);
        assert_eq!(ngi.groups_1554a8[LIMIT_WORD], 1);
        assert_eq!(ngi.groups_1554a8[FLAGS_WORD] & 1, 1);
        assert_eq!(&ngi.classes_3a758[3001..3003], &[1, scene]);
        assert!(ngi.heap.mapped(scene));
    }
}
