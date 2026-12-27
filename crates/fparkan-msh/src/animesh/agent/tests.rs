use super::*;
use proptest::prelude::*;
use std::process::Command;

const REQUEST: usize = 8 * 4;
const RESPONSE: usize = (2 + 4 * 4) * 4;
const OWNER: u32 = 0x6000_0000;

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

fn put(bytes: &mut [u8], at: usize, value: u32) {
    bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

#[derive(Default)]
struct Host {
    allocate: bool,
    construct: bool,
    load: bool,
    count: usize,
    events: [[u32; 4]; 4],
}

impl Host {
    fn event(&mut self, event: [u32; 4]) {
        self.events[self.count] = event;
        self.count += 1;
    }
}

impl AgentLoadHost for Host {
    type Allocation = u32;
    type Agent = u32;

    fn allocate_agent(&mut self, size: u32) -> Option<u32> {
        self.event([1, size, 0, 0]);
        self.allocate.then_some(OWNER)
    }

    fn construct_1000(&mut self, allocation: u32, owner: u32, argument: u32) -> Option<u32> {
        assert_eq!(allocation, OWNER);
        self.event([2, owner, argument, 1]);
        self.construct.then_some(allocation)
    }

    fn load_2ff0(&mut self, agent: &mut u32, file: u32, name: u32) -> u32 {
        assert_eq!(*agent, OWNER);
        self.event([3, file, name, 1]);
        if self.load {
            OWNER
        } else {
            0
        }
    }

    fn destroy_1190(&mut self, agent: u32, flags: u32) {
        assert_eq!(agent, OWNER);
        self.event([4, flags, 1, 0]);
    }
}

fn packet(args: [u32; 8]) -> Vec<u8> {
    let mut result = vec![0; REQUEST + RESPONSE];
    for (i, value) in args.into_iter().enumerate() {
        put(&mut result, i * 4, value);
    }
    result
}

fn run(bytes: &mut [u8]) -> u32 {
    let [file, name, owner, argument, allocate, construct, load, release] =
        std::array::from_fn(|i| word(bytes, i * 4));
    let mut host = Host {
        allocate: allocate != 0,
        construct: construct != 0,
        load: load != 0,
        ..Host::default()
    };
    let result = load_agent_16a00(&mut host, file, name, owner, argument);
    let offset = if let Some(interface) = result {
        assert_eq!(*interface.owner(), OWNER);
        if release != 0 {
            interface.destroy(&mut host, 1);
        }
        AgentInterface::<u32>::OFFSET
    } else {
        0
    };
    let reply = &mut bytes[REQUEST..];
    put(reply, 0, offset);
    put(reply, 4, host.count as u32);
    for (i, event) in host.events.into_iter().enumerate() {
        for (j, value) in event.into_iter().enumerate() {
            put(reply, 8 + i * 16 + j * 4, value);
        }
    }
    0
}

fn native(inputs: &[Vec<u8>]) -> Vec<(u32, Vec<u8>)> {
    let mut command = Command::new(
        std::env::var_os("FPARKAN_ANIMESH_LOAD_AGENT_ORACLE").expect("x86 LoadAgent oracle"),
    );
    let root = std::env::var_os("FPARKAN_GOG_ROOT").expect("GOG root");
    command.arg(std::path::Path::new(&root).join("AniMesh.dll"));
    crate::oracle::standalone_results(command, REQUEST, RESPONSE, inputs)
}

#[test]
fn load_agent_owns_and_releases_at_the_native_boundary() {
    for flags in 0..64 {
        let mut bytes = packet([
            flags & 1,
            flags & 2,
            0xdead_beef,
            0x8000_0000,
            flags & 4,
            flags & 8,
            flags & 16,
            flags & 32,
        ]);
        assert_eq!(run(&mut bytes), 0);
        let reply = &bytes[REQUEST..];
        let valid = flags & 3 == 3;
        let allocated = valid && flags & 4 != 0;
        let constructed = allocated && flags & 8 != 0;
        let loaded = constructed && flags & 16 != 0;
        assert_eq!(word(reply, 0), if loaded { 0x130 } else { 0 });
        let count = usize::from(valid)
            + usize::from(allocated)
            + usize::from(constructed)
            + usize::from(constructed && (!loaded || flags & 32 != 0));
        assert_eq!(word(reply, 4), count as u32);
        if constructed && (!loaded || flags & 32 != 0) {
            assert_eq!(word(reply, 8 + (count - 1) * 16), 4);
            assert_eq!(word(reply, 12 + (count - 1) * 16), 1);
        }
    }
}

#[test]
#[ignore = "requires the SHA-checked GOG AniMesh.dll and x86 LoadAgent oracle"]
fn load_agent_matches_animesh_16a00() {
    crate::property::compare(
        "AniMesh.dll RVA 0x16a00",
        crate::property::seed(0x16a00),
        256,
        (
            prop_oneof![Just(0), any::<u32>()],
            prop_oneof![Just(0), any::<u32>()],
            any::<u32>(),
            any::<u32>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
            any::<bool>(),
        ),
        |(file, name, owner, argument, allocate, construct, load, release)| {
            packet([
                file,
                name,
                owner,
                argument,
                u32::from(allocate),
                u32::from(construct),
                u32::from(load),
                u32::from(release),
            ])
        },
        native,
        run,
    );
}
