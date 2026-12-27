use super::*;
use std::collections::BTreeMap;

const OWNER: u32 = 0x1000_0000;
const PROVIDER: u32 = 0x2000_0000;
const AUX: u32 = 0x2100_0000;
const PROFILE: u32 = 0x2200_0000;
const ROW: u32 = 0x2300_0000;
const SOURCE: u32 = 0x2400_0000;
const VALUE: u32 = 0x2500_0000;

struct Host {
    memory: BTreeMap<u32, u32>,
    checkpoints: Vec<&'static str>,
    fail_at: Option<&'static str>,
    aux_calls: usize,
}

impl Host {
    fn new(fail_at: Option<&'static str>) -> Self {
        let mut memory = BTreeMap::new();
        for offset in (0..0x2c).step_by(4) {
            memory.insert(ROW + offset, 0);
        }
        memory.insert(ROW, SOURCE);
        memory.insert(SOURCE + 8, 0x3f80_0000);
        memory.insert(VALUE, 0x3f80_0000);
        for offset in (0..0x6c).step_by(4) {
            memory.insert(PROFILE + offset, 0x3f80_0000);
        }
        Self {
            memory,
            checkpoints: Vec::new(),
            fail_at,
            aux_calls: 0,
        }
    }

    fn checkpoint(
        &mut self,
        name: &'static str,
        stack: &mut X87Stack,
        before: u32,
        after: u32,
    ) -> Result<(), &'static str> {
        self.checkpoints.push(name);
        if self.fail_at == Some(name) {
            return Err(name);
        }
        let mut copy = *stack;
        assert_eq!(copy.fstp_m32(), before);
        stack.fld_m32(after);
        Ok(())
    }
}

impl ControlInitHost for Host {
    type Error = &'static str;

    fn query(
        &mut self,
        owner: &mut ControlInitImage,
        selector: u32,
        offset: u32,
        stack: &mut X87Stack,
    ) -> Result<(), Self::Error> {
        if selector == 6 {
            self.checkpoints.push("prefix");
            if self.fail_at == Some("prefix") {
                return Err("prefix");
            }
            stack.fld_m32(0x3f80_0000);
        }
        if offset == 0x20 {
            owner[0x20 / 4] = PROVIDER;
        } else if offset == 0x38 {
            owner[0x38 / 4] = AUX;
        }
        Ok(())
    }

    fn get_queue(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn get_world(
        &mut self,
        _: &mut ControlInitImage,
        _: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        Ok(0)
    }
    fn device(&mut self, _: u32, _: u32) -> Result<&mut [u32; 18], Self::Error> {
        Err("unexpected device")
    }
}

impl ControlProfileHost for Host {
    type Error = &'static str;

    fn read_word(
        &mut self,
        _: &ControlInitImage,
        address: u32,
        offset: u32,
    ) -> Result<u32, Self::Error> {
        self.memory
            .get(&address.wrapping_add(offset))
            .copied()
            .ok_or("read")
    }

    fn write_word(
        &mut self,
        _: &mut ControlInitImage,
        address: u32,
        offset: u32,
        value: u32,
    ) -> Result<(), Self::Error> {
        *self
            .memory
            .get_mut(&address.wrapping_add(offset))
            .ok_or("write")? = value;
        Ok(())
    }

    fn call(
        &mut self,
        _: &mut ControlInitImage,
        receiver: u32,
        slot: u32,
        args: &[u32],
        output: &mut [u32],
        stack: &mut X87Stack,
    ) -> Result<u32, Self::Error> {
        if receiver == PROVIDER {
            match slot {
                0xc => {
                    if args[1] == 0xd {
                        self.checkpoint("f940", stack, 0x3f80_0000, 0x4000_0000)?;
                    }
                    output[0] = VALUE;
                }
                0x38 => self.checkpoint("fac0", stack, 0x4000_0000, 0x4040_0000)?,
                0x3c | 0x48 | 0x34 => {}
                _ => return Err("provider slot"),
            }
        } else if receiver == OWNER + 4 && slot == 0xc {
            output[0] = 0x3f80_0000;
        } else if receiver == AUX && slot == 0xc {
            self.aux_calls += 1;
            if self.aux_calls == 2 {
                self.checkpoint("fca0", stack, 0x4040_0000, 0x4080_0000)?;
                return Ok(1);
            }
        } else if receiver == AUX && slot == 0x20 {
            return Ok(5);
        } else if receiver != AUX || slot != 0x18 {
            return Err("receiver");
        }
        Ok(0)
    }
}

fn owner() -> ControlInitImage {
    let mut owner = [0; 0x5c4 / 4];
    owner[0x50 / 4] = 10;
    owner[0x46c / 4] = PROFILE;
    owner[0x55c / 4] = ROW;
    owner[0x560 / 4] = 1;
    owner
}

#[test]
fn initialization_shares_the_stack_and_stops_at_each_host_error() {
    let address = NonZeroU32::new(OWNER).unwrap();
    let stages = ["prefix", "f940", "fac0", "fca0"];
    let mut image = owner();
    let mut stack = X87Stack::EMPTY;
    let mut host = Host::new(None);
    initialize_owner_7830_4_0(&mut image, address, &mut host, &mut stack).unwrap();
    assert_eq!(host.checkpoints, stages);
    assert_eq!(stack.fstp_m32(), 0x4080_0000);
    assert_eq!(stack.fstp_m32(), 0x4040_0000);
    assert_eq!(stack.fstp_m32(), 0x4000_0000);
    assert_eq!(stack.fstp_m32(), 0x3f80_0000);

    for (index, stage) in stages.into_iter().enumerate() {
        let mut image = owner();
        let mut stack = X87Stack::EMPTY;
        let mut host = Host::new(Some(stage));
        assert_eq!(
            initialize_owner_7830_4_0(&mut image, address, &mut host, &mut stack),
            Err(stage)
        );
        assert_eq!(host.checkpoints, stages[..=index]);
    }
}
