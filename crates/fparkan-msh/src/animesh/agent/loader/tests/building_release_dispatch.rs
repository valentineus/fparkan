use super::*;
use fparkan_terrain::building_agent::{publish_agent_329c1, AgentDiagnostic, BuildingAgentCalls};
use fparkan_terrain::building_release::{
    dispatch_335b0::{release_building_slot_4, BuildingDispatchOutcome},
    normal_33280::BuildingReleaseEntry,
};
use fparkan_x87::ngi32::driver::Heap;
use std::cell::RefCell;

#[test]
fn loaded_owner_is_released_through_the_live_building_slot() {
    use crate::animesh::agent::{
        destroy::release_secondary_1300, load_agent_16a00, loader::AgentScenePipeline,
    };

    const BUILDING: u32 = 0x10000;
    const IMAGE: u32 = 0x2000_0000;
    const SP: u32 = 0x6500_0080;
    const IFACE1: u32 = 0x6100_0000;
    const IFACE2: u32 = 0x6100_1000;
    const TABLE1: u32 = 0x6100_2000;
    const TABLE2: u32 = 0x6100_3000;
    const HEADER: u32 = 0x6100_4000;
    const QUERY_METHOD: u32 = 0x1000_12d0;
    const FS: u32 = 0x3456_7890;

    struct Queries<'a>(&'a AgentLoadImage);
    impl BuildingAgentCalls for Queries<'_> {
        type Error = &'static str;

        fn query(
            &mut self,
            heap: &mut Heap,
            receiver: u32,
            method: u32,
            iid: u32,
            destination: u32,
        ) -> Result<u32, Self::Error> {
            assert_eq!((receiver, method), (OWNER + 0x130, QUERY_METHOD));
            let mut out = heap.word(destination, 0);
            let eax = crate::animesh_scene::query::query_secondary_12d0(iid, &mut out, |offset| {
                self.0
                    .words
                    .get(((offset + 0x130) / 4) as usize)
                    .copied()
                    .ok_or("query slot")
            })?;
            heap.set_word(destination, out, 0);
            Ok(eax)
        }

        fn diagnostic_4fe60(
            &mut self,
            _: &mut Heap,
            _: AgentDiagnostic,
        ) -> Result<(), Self::Error> {
            panic!("unexpected publication diagnostic")
        }
    }

    // The same controlled loader fixture used by the publication test.
    let input = [
        0x554c_5442,
        0,
        0,
        1,
        3,
        1,
        1,
        0,
        1,
        2,
        1,
        2,
        17,
        5,
        6,
        0,
        0,
        u32::MAX,
    ];
    let mut host = Host::new(input);
    {
        let mut pipeline = AgentScenePipeline::new(&mut host);
        let mut interface = Some(load_agent_16a00(&mut pipeline, FILE, NAME, 0, 0).unwrap());
        let scene = interface.as_ref().unwrap().owner();
        let secondary_table = scene.words[0x130 / 4];
        let owner_table = scene.words[0];
        let mut heap = Heap::default();
        heap.blocks.insert(BUILDING, vec![0; 0x118 / 4]);
        heap.blocks.insert(SP - 0x100, vec![0xaaaa_aaaa; 0x110 / 4]);
        heap.set_word(SP, 0x1234_5678, 0);
        heap.blocks.insert(OWNER + 0x130, vec![secondary_table]);
        heap.blocks
            .insert(secondary_table, vec![QUERY_METHOD, 0x1000_1300]);
        heap.blocks.insert(OWNER, vec![owner_table]);
        heap.blocks.insert(owner_table, vec![0; 0x5c / 4]);
        heap.set_word(owner_table + 0x58, 0x1000_1190, 0);
        publish_agent_329c1(
            &mut heap,
            &mut Queries(scene),
            BUILDING,
            OWNER + 0x130,
            IMAGE,
        )
        .unwrap();

        // The building's +8 interface uses the live table installed by its
        // constructor. Its slot +4 is +339d0, which adjusts back to BUILDING.
        heap.set_word(BUILDING + 8, IMAGE + 0x654f4, 0);
        heap.blocks
            .insert(IMAGE + 0x654f4, vec![IMAGE + 0x339f0, IMAGE + 0x339d0]);
        heap.blocks.insert(IFACE1, vec![TABLE1]);
        heap.blocks.insert(IFACE2, vec![TABLE2]);
        heap.blocks.insert(TABLE1, vec![0, 0x1111]);
        heap.blocks.insert(TABLE2, vec![0, 0x2222]);
        heap.blocks.insert(HEADER, vec![HEADER, 0, HEADER]);
        heap.blocks.insert(IMAGE + 0x72694, vec![2, 0]);
        for (offset, value) in [(0xc4, IFACE1), (0xc0, IFACE2), (0x108, HEADER)] {
            heap.set_word(BUILDING + offset, value, 0);
        }

        let frees = RefCell::new(Vec::new());
        let mut fs = FS;
        let outcome = release_building_slot_4(
            &mut heap,
            IMAGE,
            BuildingReleaseEntry {
                ecx: BUILDING + 8,
                ebx: 1,
                esi: 2,
                edi: 3,
                esp: SP,
            },
            0,
            &mut fs,
            |heap, fs, block, site| {
                frees.borrow_mut().push((site, block));
                if site == 0x339e0 {
                    assert_eq!((*fs, block), (FS, BUILDING));
                    assert!(heap.blocks.remove(&BUILDING).is_some());
                }
                Ok::<_, &'static str>(0)
            },
            |heap, fs, receiver, table, method| {
                assert_eq!(*fs, SP - 20);
                if receiver == OWNER + 0x130 {
                    assert_eq!((table, method), (secondary_table, 0x1000_1300));
                    release_secondary_1300(heap, receiver, |_, owner, table, method, flags| {
                        assert_eq!(
                            (owner, table, method, flags),
                            (OWNER, owner_table, 0x1000_1190, 1)
                        );
                        interface.take().unwrap().destroy(&mut pipeline, flags);
                        Ok::<_, &'static str>(owner)
                    })
                    .map_err(|_| "secondary release")
                } else {
                    assert!(matches!(
                        (receiver, table, method),
                        (IFACE1, TABLE1, 0x1111) | (IFACE2, TABLE2, 0x2222)
                    ));
                    Ok(0)
                }
            },
        )
        .unwrap();
        assert!(matches!(outcome, BuildingDispatchOutcome::Returned(state)
            if state.eax == 0 && state.esp == SP + 4 && state.eip == 0x1234_5678));
        assert_eq!(fs, FS);
        assert!(interface.is_none());
        assert_eq!(
            frees.into_inner(),
            [
                (0x333a0, 0),
                (0x333ac, 0),
                (0x369c1, HEADER),
                (0x339e0, BUILDING)
            ]
        );
        assert!(!heap.mapped(BUILDING));
    }
    assert_eq!(host.events.iter().filter(|event| event[0] == 32).count(), 1);
    assert_eq!(&host.events.last().unwrap()[..2], &[32, OWNER]);
}
