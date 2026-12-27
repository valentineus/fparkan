use super::*;
use proptest::prelude::*;
use std::process::Command;

const WORDS: usize = 0x7bc / 4;
const REQUEST: usize = 6 * 4;
const RESPONSE: usize = (2 + 24 * 4 + WORDS) * 4;
const SCENE: u32 = 0x6000_0000;
const CHILDREN: u32 = 0x6100_0000;
const ALTERNATE: u32 = 0x6100_0100;
const NAMES: u32 = 0x6200_0000;
const MANAGER: u32 = 0x6300_0000;
const CHILD: u32 = 0x6400_0000;
const OTHER_CHILD: u32 = 0x6500_0000;
const SLOTS: [u32; 14] = [
    0x17c, 0x180, 0x178, 0x158, 0x15c, 0x14c, 0x140, 0x174, 0x150, 0x154, 0x184, 0x16c, 0x170,
    0x6f4,
];

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

fn packet(args: [u32; 6]) -> Vec<u8> {
    let mut bytes = vec![0; REQUEST + RESPONSE];
    for (i, value) in args.into_iter().enumerate() {
        put(&mut bytes, i * 4, value);
    }
    bytes
}

struct Host {
    nulls: u32,
    mutation: u32,
    child_changed: bool,
    manager_changed: bool,
    events: Vec<[u32; 4]>,
}

impl Host {
    fn event(&mut self, event: [u32; 4]) {
        self.events.push(event);
    }
}

impl AgentDestroyHost for Host {
    type Agent = [u32; WORDS];
    type Error = &'static str;

    fn object_address(&self, _: &Self::Agent) -> u32 {
        SCENE
    }

    fn word(&mut self, agent: &Self::Agent, offset: u32) -> Result<u32, Self::Error> {
        if offset & 3 != 0 {
            return Err("unaligned scene word");
        }
        agent
            .get((offset / 4) as usize)
            .copied()
            .ok_or("scene word")
    }

    fn set_vtable(
        &mut self,
        agent: &mut Self::Agent,
        offset: u32,
        rva: u32,
    ) -> Result<(), Self::Error> {
        agent[(offset / 4) as usize] = 0x1000_0000 + rva;
        Ok(())
    }

    fn child_word(&mut self, storage: u32, byte_offset: u32) -> Result<u32, Self::Error> {
        if byte_offset & 3 != 0 || byte_offset >= 16 {
            return Err("child offset");
        }
        let base = match storage {
            CHILDREN => CHILD,
            ALTERNATE => OTHER_CHILD,
            _ => return Err("child storage"),
        };
        let index = byte_offset / 4;
        Ok(if self.nulls & (1 << index) != 0 {
            0
        } else {
            base + index * 4
        })
    }

    fn delete_game_object(
        &mut self,
        agent: &mut Self::Agent,
        child: u32,
        flags: u32,
    ) -> Result<(), Self::Error> {
        self.event([1, child, flags, agent[0]]);
        if !self.child_changed && self.mutation & 1 != 0 {
            self.child_changed = true;
            agent[0x10 / 4] = ALTERNATE;
            agent[0x14 / 4] = 0;
        }
        Ok(())
    }

    fn destroy_interface(
        &mut self,
        agent: &mut Self::Agent,
        interface: u32,
    ) -> Result<(), Self::Error> {
        self.event([2, interface, 4, agent[0]]);
        if !self.manager_changed {
            self.manager_changed = true;
            if self.mutation & 2 != 0 {
                agent[0x180 / 4] = 0;
            }
            if self.mutation & 4 != 0 {
                agent[0x6e4 / 4] = 0;
            }
            if self.mutation & 8 != 0 {
                agent[0x10 / 4] = ALTERNATE;
            }
        }
        Ok(())
    }

    fn delete_allocation(
        &mut self,
        agent: &mut Self::Agent,
        address: u32,
    ) -> Result<(), Self::Error> {
        self.event([3, address, agent[0x6e0 / 4], agent[0]]);
        Ok(())
    }
}

fn run(bytes: &mut [u8]) -> u32 {
    let [mask, count, nulls, flags, mutation, seed] = std::array::from_fn(|i| word(bytes, i * 4));
    let mut scene =
        std::array::from_fn(|i| seed.wrapping_add((i as u32).wrapping_mul(73)) ^ (i as u32 >> 3));
    scene[0x10 / 4] = if count as i32 > 0 || seed & 1 != 0 {
        CHILDREN
    } else {
        0
    };
    scene[0x14 / 4] = count;
    scene[0x6e0 / 4] = 0xdead_6e00;
    scene[0x6e4 / 4] = if seed & 2 != 0 { NAMES } else { 0 };
    for (i, offset) in SLOTS.into_iter().enumerate() {
        scene[offset as usize / 4] = if mask & (1 << i) != 0 {
            MANAGER + (i as u32 + 1) * 4
        } else {
            0
        };
    }
    let mut host = Host {
        nulls,
        mutation,
        child_changed: false,
        manager_changed: false,
        events: Vec::new(),
    };
    let result = destroy_agent_1190(&mut host, &mut scene, flags).unwrap();
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, result);
    put(reply, 4, host.events.len() as u32);
    assert!(host.events.len() <= 24);
    for (i, event) in host.events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            put(reply, 8 + (i * 4 + j) * 4, value);
        }
    }
    for (i, value) in scene.into_iter().enumerate() {
        put(reply, (2 + 24 * 4 + i) * 4, value);
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = Command::new(
        std::env::var_os("FPARKAN_ANIMESH_DESTROY_ORACLE").expect("x86 destruction oracle"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn destruction_reads_live_slots_and_keeps_dangling_words() {
    let mut bytes = packet([0x3fff, 3, 4, 1, 15, 3]);
    assert_eq!(run(&mut bytes), 0);
    let reply = &bytes[REQUEST..];
    assert_eq!(word(reply, 0), SCENE);
    assert_eq!(
        (0..4).map(|i| word(reply, 8 + i * 4)).collect::<Vec<_>>(),
        [1, 0, 1, 0x1002_01d4]
    );
    assert_eq!(word(reply, 8 + 16 + 4), OTHER_CHILD + 4);
    assert_eq!(word(reply, 8 + 32 + 4), OTHER_CHILD);
    let count = word(reply, 4) as usize;
    assert_eq!(word(reply, 8 + (count - 2) * 16 + 4), ALTERNATE);
    assert_eq!(word(reply, 8 + (count - 1) * 16 + 4), SCENE);
    let scene = (2 + 24 * 4) * 4;
    assert_eq!(word(reply, scene), 0x1002_0d28);
    assert_eq!(word(reply, scene + 0x10), ALTERNATE);
    assert_eq!(word(reply, scene + 0x14), 0);
    assert_eq!(word(reply, scene + 0x6e0), 0x1002_0230);
    assert_eq!(word(reply, scene + 0x6e4), 0);
    assert_eq!(word(reply, scene + 0x180), 0);
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 destruction oracle"]
fn destruction_matches_animesh_1190() {
    crate::property::compare(
        "AniMesh.dll RVA 0x1190 + 0x11b0 + 0x174a0 + 0x17480",
        crate::property::seed(0x1190),
        256,
        (
            any::<u32>(),
            prop_oneof![Just(u32::MAX), 0u32..=4],
            0u32..16,
            any::<u32>(),
            0u32..16,
            any::<u32>(),
        ),
        |(mask, count, nulls, flags, mutation, seed)| {
            packet([mask, count, nulls, flags, mutation, seed])
        },
        native,
        run,
    );
}

#[test]
fn secondary_release_uses_the_current_owner_table_and_clears_eax() {
    const OWNER: u32 = 0x6000_0000;
    const TABLE: u32 = 0x1002_01d4;
    let mut heap = Heap::default();
    heap.blocks.insert(OWNER, vec![TABLE]);
    heap.blocks.insert(TABLE, vec![0; 0x5c / 4]);
    heap.set_word(TABLE + 0x58, 0x1000_1190, 0);
    let result = release_secondary_1300(
        &mut heap,
        OWNER + 0x130,
        |heap, owner, table, method, flags| {
            assert_eq!(
                (owner, table, method, flags),
                (OWNER, TABLE, 0x1000_1190, 1)
            );
            heap.set_word(owner, 0x1234, 0);
            Ok::<_, ()>(OWNER)
        },
    );
    assert_eq!(result, Ok(0));
    assert_eq!(heap.word(OWNER, 0), 0x1234);
}

#[test]
fn secondary_release_preserves_fault_sites_and_the_null_adjustment() {
    let mut heap = Heap::default();
    let call = |_: &mut Heap, _, _, _, _| -> Result<u32, ()> { panic!("unexpected virtual call") };
    assert_eq!(release_secondary_1300(&mut heap, 0x130, call), Ok(0));
    assert_eq!(
        release_secondary_1300(&mut heap, 0, call),
        Err(SecondaryReleaseError::Access {
            site: 0x130a,
            address: 0xffff_fed0
        })
    );
    heap.blocks.insert(SCENE, vec![MANAGER]);
    assert_eq!(
        release_secondary_1300(&mut heap, SCENE + 0x130, call),
        Err(SecondaryReleaseError::Access {
            site: 0x130e,
            address: MANAGER + 0x58
        })
    );
    heap.blocks.insert(MANAGER, vec![0; 0x5c / 4]);
    assert_eq!(
        release_secondary_1300(&mut heap, SCENE + 0x130, |_, _, _, _, _| Err(42)),
        Err(SecondaryReleaseError::Call {
            site: 0x130e,
            error: 42
        })
    );
}
