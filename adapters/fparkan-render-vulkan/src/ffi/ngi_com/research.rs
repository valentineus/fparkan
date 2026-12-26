//! Net's offline owner and the World3D queue interface.

use std::sync::Arc;

use fparkan_platform::net::instances::{
    create_network_instance_7820, destroy_network_globals_4930, get_network_interface_78c0,
    initialize_48f0, release_network_4d90, setup_network_4ad0, InstanceMemory,
};
use fparkan_platform::net::{local_player_id, session_mode};
#[cfg(test)]
use fparkan_world::registry::{get_queue_5230, network_interface_55e0};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};

use super::{Dx7, Ngi};

pub(super) const NET_IMAGE: u32 = 0x023c_0000;
const WORLD_TABLE: u32 = 0x1002_0a18;
const NET_TABLE: u32 = NET_IMAGE + 0xe6d8;
const NET_WORDS: [(u32, u32); 12] = [
    (0xe6cc, 0x11d1_a870),
    (0xe6d8 + 4, NET_IMAGE + 0x4d90),
    (0xe6d8 + 8, NET_IMAGE + 0x4ad0),
    (0xe6d8 + 0x30, NET_IMAGE + 0x4ac0),
    (0xe6d8 + 0x3c, NET_IMAGE + 0x6150),
    (0xe6d8 + 0x54, NET_IMAGE + 0x4eb0),
    (0xe6d8 + 0x68, NET_IMAGE + 0x6d20),
    (0xe6d8 + 0x70, NET_IMAGE + 0x5a20),
    (0xe7f8, 0),
    (0xe7fc, 0),
    (0xe800, 0),
    (0xe804, 0),
];

struct NetMemory<'a> {
    heap: &'a mut Heap,
    dx7: &'a mut Dx7,
}

impl InstanceMemory for NetMemory<'_> {
    fn read_word(&mut self, address: u32, rva: u32) -> u32 {
        self.heap.word(address, rva)
    }
    fn read_byte(&mut self, address: u32, rva: u32) -> u8 {
        self.heap.byte(address, rva)
    }
    fn write_word(&mut self, address: u32, value: u32, rva: u32) {
        self.heap.set_word(address, value, rva);
    }
    fn write_byte(&mut self, address: u32, value: u8, rva: u32) {
        self.heap.set_byte(address, value, rva);
    }
    fn allocate(&mut self, size: u32, rva: u32) -> u32 {
        new_block(self.heap, self.dx7, size, rva)
    }
    fn free(&mut self, address: u32, rva: u32) {
        delete_block(self.heap, self.dx7, address, rva);
    }
}

fn net_slot(heap: &Heap, owner: u32, slot: u32, target: u32, rva: u32) -> u32 {
    let table = heap.word(owner, rva);
    assert_eq!(
        table, NET_TABLE,
        "Net.dll RVA {rva:#x}: unexpected owner table"
    );
    assert_eq!(
        heap.word(table + slot, rva),
        NET_IMAGE + target,
        "Net.dll RVA {rva:#x}: unexpected slot"
    );
    table
}

fn owner_bytes(heap: &Heap, owner: u32, rva: u32) -> &[u8; 0x3a44] {
    heap.bytes(owner, rva)[..0x3a44]
        .try_into()
        .expect("Net owner")
}

/// MisLoad @33e8 calls GetQueue, queue +90, then Net +30.
#[cfg(test)]
pub(in crate::ffi) fn world_queue_mode_33e8(
    heap: &Heap,
    count: u32,
    queue: u32,
) -> Result<u32, u32> {
    let queue = get_queue_5230(count, queue);
    if queue == 0 {
        return Err(0x33f0);
    }
    let table = heap.word(queue, 0x33ed);
    if table != WORLD_TABLE
        || !heap.mapped(table + 0x90)
        || heap.word(table + 0x90, 0x33f0) != 0x1000_55e0
    {
        return Err(0x33f0);
    }
    let owner = network_interface_55e0(heap, queue);
    if owner == 0 {
        return Err(0x33fa);
    }
    net_slot(heap, owner, 0x30, 0x4ac0, 0x33fa);
    Ok(session_mode(owner_bytes(heap, owner, 0x33fa)))
}

impl Ngi {
    pub(super) fn attach_net_48f0(&mut self, dx7: &mut Dx7) {
        if self.net_attached {
            return;
        }
        for (rva, value) in NET_WORDS {
            self.heap
                .map_module(NET_IMAGE + rva, Arc::from(value.to_le_bytes()));
        }
        self.heap
            .map_module(WORLD_TABLE + 0x90, Arc::from(0x1000_55e0u32.to_le_bytes()));
        assert!(self
            .heap
            .blocks
            .insert(NET_IMAGE + 0x21008, vec![0; 3])
            .is_none());
        let incoming = self.heap.word(NET_IMAGE + 0xe6cc, 0x48e0);
        initialize_48f0(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            NET_IMAGE,
            incoming,
        );
        self.net_attached = true;
    }

    pub(super) fn net_get_78c0(&mut self, dx7: &mut Dx7, index: u32) -> u32 {
        get_network_interface_78c0(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            NET_IMAGE,
            index,
        )
    }

    pub(super) fn net_create_7820(&mut self, dx7: &mut Dx7, index: u32) -> Result<u32, u32> {
        create_network_instance_7820(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            NET_IMAGE,
            0,
            index,
        )
    }

    pub(super) fn net_setup_4ad0(&mut self, dx7: &mut Dx7, owner: u32) {
        net_slot(&self.heap, owner, 8, 0x4ad0, 0x52e8);
        setup_network_4ad0(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            owner,
            [0; 4],
            owner,
        );
    }

    pub(super) fn net_release_4d90(&mut self, dx7: &mut Dx7, owner: u32) -> Result<u32, u32> {
        net_slot(&self.heap, owner, 4, 0x4d90, 0x557d);
        release_network_4d90(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            NET_IMAGE,
            owner,
        )
    }

    pub(super) fn net_world_mode_53e1(&mut self, queue: u32) -> u32 {
        self.world_local_player_13b2fc = 0;
        let owner = self.heap.word(queue + 0xc, 0x53cb);
        if owner != 0 {
            let table = net_slot(&self.heap, owner, 0x3c, 0x6150, 0x53d9);
            local_player_id(
                owner_bytes(&self.heap, owner, 0x53d9),
                &mut self.world_local_player_13b2fc,
                table,
            );
        }
        let owner = self.heap.word(queue + 0xc, 0x53dc);
        net_slot(&self.heap, owner, 0x30, 0x4ac0, 0x53e1);
        let mode = session_mode(owner_bytes(&self.heap, owner, 0x53e1));
        self.world_net_mode_2a470 = mode;
        mode
    }

    pub(in crate::ffi) fn detach_net_4930(&mut self, dx7: &mut Dx7) {
        if !self.net_attached {
            return;
        }
        destroy_network_globals_4930(
            &mut NetMemory {
                heap: &mut self.heap,
                dx7,
            },
            NET_IMAGE,
        );
        assert!(self.heap.blocks.remove(&(NET_IMAGE + 0x21008)).is_some());
        for (rva, _) in NET_WORDS {
            assert!(self.heap.modules.remove(&(NET_IMAGE + rva)).is_some());
        }
        assert!(self.heap.modules.remove(&(WORLD_TABLE + 0x90)).is_some());
        self.net_attached = false;
    }
}
