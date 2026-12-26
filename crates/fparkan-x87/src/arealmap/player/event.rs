use super::event_arrays::{grow_event_bytes_25e0, replace_event_rows_2200};
use super::PlayerRowCall;
use crate::arealmap::arrays::player_rows::PlayerRowMemory;
use crate::arealmap::scene::get_system_14580;
use crate::ngi32::driver::Heap;

/// Calls made by message 4 of the player owner.
pub trait PlayerEventHost: PlayerRowMemory + Sized {
    fn get_queue(&mut self, heap: &mut Heap) -> u32;
    /// World3D queue's first landscape, slot +0x30.
    fn first_landscape(&mut self, heap: &mut Heap, queue: u32) -> u32;
    /// Query the landscape's system interface. Return the original success flag.
    fn query_system(&mut self, heap: &mut Heap, object: u32, id: u32, out: &mut u32) -> u32;
    /// Invoke the named logging routine with its receiver and optional argument.
    fn log_call(&mut self, heap: &mut Heap, rva: u32, receiver: u32, arg: Option<u32>) -> u32;
    fn process_error(&mut self, heap: &mut Heap, message: u32, rva: u32);
    /// The timestamp instruction at 0x13ac or 0x1454.
    fn timestamp(&mut self, heap: &mut Heap, rva: u32) -> u64;
    /// Execute the MException catch at 0x155f–0x1620, including formatting,
    /// logging and destruction, with message 4 and its original argument.
    fn caught_exception(
        &mut self,
        heap: &mut Heap,
        call: PlayerRowCall,
        argument: u32,
        record: [u32; 6],
    );
}

fn profile_enter(heap: &mut Heap, slot: u32, host: &mut impl PlayerEventHost) {
    let profile = heap.word(slot, 0x1393);
    if profile == 0 {
        return;
    }
    let calls = heap.word(profile.wrapping_add(8), 0x13a9).wrapping_add(1);
    heap.set_word(profile.wrapping_add(8), calls, 0x13a9);
    let time = host.timestamp(heap, 0x13ac);
    let profile = heap.word(slot, 0x13ae);
    let stack = heap.word(profile.wrapping_add(0xc), 0x13b4);
    let depth = heap.word(stack, 0x13b7);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(entry, time as u32, 0x13b9);
    heap.set_word(entry.wrapping_add(4), (time >> 32) as u32, 0x13bd);
    let stack = heap.word(profile.wrapping_add(0xc), 0x13c1);
    let depth = heap.word(stack, 0x13c4).wrapping_add(1);
    heap.set_word(stack, depth, 0x13c9);
    let next = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(next, 0, 0x13cb);
    heap.set_word(next.wrapping_add(4), 0, 0x13cf);
}

fn profile_leave(heap: &mut Heap, slot: u32, host: &mut impl PlayerEventHost) -> u32 {
    let profile = heap.word(slot, 0x1449);
    if profile == 0 {
        return 0;
    }
    let stack = heap.word(profile.wrapping_add(0xc), 0x144f);
    let depth = heap.word(stack, 0x1452).wrapping_sub(1);
    heap.set_word(stack, depth, 0x1452);
    let time = host.timestamp(heap, 0x1454);
    let profile = heap.word(slot, 0x1456);
    let stack = heap.word(profile.wrapping_add(0xc), 0x1458);
    let depth = heap.word(stack, 0x145b);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    let start_high = heap.word(entry.wrapping_add(4), 0x145d);
    let start_low = heap.word(entry, 0x1465);
    let start = u64::from(start_low) | (u64::from(start_high) << 32);
    let elapsed = time.wrapping_sub(start);
    heap.set_word(entry, elapsed as u32, 0x1469);
    heap.set_word(entry.wrapping_add(4), (elapsed >> 32) as u32, 0x146b);

    let profile = heap.word(slot, 0x146e);
    let stack = heap.word(profile.wrapping_add(0xc), 0x1470);
    let depth = heap.word(stack, 0x1473);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    let elapsed_low = heap.word(entry, 0x1475);
    let nested_low = heap.word(entry.wrapping_add(8), 0x1479);
    let nested_high = heap.word(entry.wrapping_add(12), 0x147d);
    let elapsed_high = heap.word(entry.wrapping_add(4), 0x1483);
    let elapsed = u64::from(elapsed_low) | (u64::from(elapsed_high) << 32);
    let nested = u64::from(nested_low) | (u64::from(nested_high) << 32);
    let exclusive = elapsed.wrapping_sub(nested);
    let (low, carry) = heap.word(profile, 0x1487).overflowing_add(exclusive as u32);
    heap.set_word(profile, low, 0x148d);
    let high = heap
        .word(profile.wrapping_add(4), 0x148f)
        .wrapping_add((exclusive >> 32) as u32)
        .wrapping_add(u32::from(carry));
    heap.set_word(profile.wrapping_add(4), high, 0x1494);
    profile
}

fn missing_dependency(
    heap: &mut Heap,
    call: PlayerRowCall,
    host: &mut impl PlayerEventHost,
    system: bool,
) {
    let logger = call.image.wrapping_add(0x43420);
    host.log_call(heap, 0x2ce40, logger, None);
    let log = host.log_call(heap, 0x2d360, logger, Some(0));
    host.log_call(
        heap,
        0x2ced0,
        log,
        Some(
            call.image
                .wrapping_add(if system { 0x3d1a0 } else { 0x3d130 }),
        ),
    );
    let log = host.log_call(heap, 0x2d360, logger, Some(0));
    host.log_call(
        heap,
        0x2ced0,
        log,
        Some(
            call.image
                .wrapping_add(if system { 0x3d1d4 } else { 0x3d15c }),
        ),
    );
    host.process_error(
        heap,
        call.image
            .wrapping_add(if system { 0x3d1f0 } else { 0x3d178 }),
        0x1441,
    );
}

fn area_count(heap: &Heap, player: u32, call: PlayerRowCall, rva: u32) -> u32 {
    let system = heap.word(player.wrapping_add(0xc), rva);
    assert_eq!(
        heap.word(system, if rva == 0x14f8 { 0x14fe } else { 0x1511 }),
        call.image.wrapping_add(0x39810),
        "ArealMap.dll RVA {rva:#x}: unsupported system interface"
    );
    system_area_count_20300(heap, system)
}

/// ArealMap.dll RVA 0x20300. System interface slot +0x14.
pub fn system_area_count_20300(heap: &Heap, system: u32) -> u32 {
    heap.word(system.wrapping_add(0x28), 0x20304)
}

/// ArealMap.dll RVA 0x1370, message 4. The argument selects binding (zero)
/// or rebuilding both arrays (nonzero). The common epilogue returns the
/// profile pointer, or zero when profiling is disabled.
pub fn player_message_4_1370(
    heap: &mut Heap,
    player: u32,
    argument: u32,
    call: PlayerRowCall,
    host: &mut impl PlayerEventHost,
) -> u32 {
    let profile_slot = call.image.wrapping_add(0x42fcc);
    profile_enter(heap, profile_slot, host);
    if argument == 0 {
        let queue = host.get_queue(heap);
        heap.set_word(player.wrapping_add(8), queue, 0x13fb);
        if queue == 0 {
            missing_dependency(heap, call, host, false);
        } else {
            let system = get_system_14580(
                heap,
                host,
                &mut |host, heap| host.get_queue(heap),
                &mut |host, heap, queue| host.first_landscape(heap, queue),
                &mut |host, heap, object, id, out| host.query_system(heap, object, id, out),
            );
            heap.set_word(player.wrapping_add(0xc), system, 0x14b1);
            if system == 0 {
                missing_dependency(heap, call, host, true);
            }
        }
    } else {
        let result = (|| {
            let count = area_count(heap, player, call, 0x14f8);
            let group = player.wrapping_add(0x10);
            assert_eq!(
                heap.word(group, 0x1501),
                call.image.wrapping_add(0x39198),
                "ArealMap.dll RVA 0x1508: unsupported typed group"
            );
            replace_event_rows_2200(heap, group, count, call, host)?;
            let count = area_count(heap, player, call, 0x150b);
            let group = player.wrapping_add(0x24);
            assert_eq!(
                heap.word(group, 0x1514),
                call.image.wrapping_add(0x39180),
                "ArealMap.dll RVA 0x151b: unsupported byte group"
            );
            grow_event_bytes_25e0(heap, group, count, call, host)?;
            Ok(())
        })();
        if let Err(record) = result {
            host.caught_exception(heap, call, argument, record);
        }
    }
    profile_leave(heap, profile_slot, host)
}

#[cfg(test)]
mod tests;
