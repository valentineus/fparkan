//! The shared ArealMap profiler at image+0x42fcc.

use super::SystemUpdateHost;
use crate::ngi32::driver::Heap;

pub(super) fn enter(heap: &mut Heap, slot: u32, host: &mut impl SystemUpdateHost) {
    let profile = heap.word(slot, 0x1fa38);
    if profile == 0 {
        return;
    }
    let calls = heap.word(profile.wrapping_add(8), 0x1fa4e).wrapping_add(1);
    heap.set_word(profile.wrapping_add(8), calls, 0x1fa4e);
    let time = host.timestamp(heap, 0x1fa51);
    let profile = heap.word(slot, 0x1fa53);
    let stack = heap.word(profile.wrapping_add(0xc), 0x1fa59);
    let depth = heap.word(stack, 0x1fa5c);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(entry, time as u32, 0x1fa5e);
    heap.set_word(entry.wrapping_add(4), (time >> 32) as u32, 0x1fa62);
    let stack = heap.word(profile.wrapping_add(0xc), 0x1fa66);
    let depth = heap.word(stack, 0x1fa69).wrapping_add(1);
    heap.set_word(stack, depth, 0x1fa6c);
    let next = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    heap.set_word(next, 0, 0x1fa6e);
    heap.set_word(next.wrapping_add(4), 0, 0x1fa72);
}

#[derive(Clone, Copy)]
struct FinishSites {
    check: u32,
    stack: u32,
    decrement: u32,
    clock: u32,
    profile: u32,
    reread: bool,
    first: [u32; 6],
    second: [u32; 6],
    total: [u32; 4],
}

const NORMAL: FinishSites = FinishSites {
    check: 0,
    stack: 0,
    decrement: 0,
    clock: 0,
    profile: 0x1fae7,
    reread: false,
    first: [0x1faed, 0x1faf0, 0x1faf2, 0x1fafa, 0x1fafe, 0x1fb00],
    second: [0x1fb03, 0x1fb06, 0x1fb08, 0x1fb0c, 0x1fb10, 0x1fb16],
    total: [0x1fb1a, 0x1fb20, 0x1fb22, 0x1fb27],
};

const UNWIND: FinishSites = FinishSites {
    check: 0x2023,
    stack: 0x2029,
    decrement: 0x202e,
    clock: 0x2030,
    profile: 0x2032,
    reread: true,
    first: [0x2034, 0x2037, 0x2039, 0x2041, 0x2045, 0x2047],
    second: [0x204a, 0x204f, 0x2051, 0x2055, 0x2059, 0x205f],
    total: [0x2063, 0x2069, 0x206b, 0x2071],
};

fn finish(heap: &mut Heap, slot: u32, sites: FinishSites, host: &mut impl SystemUpdateHost) -> u32 {
    let profile = heap.word(slot, sites.check);
    if profile == 0 {
        return 0;
    }
    let stack = heap.word(profile.wrapping_add(0xc), sites.stack);
    let depth = heap.word(stack, sites.decrement).wrapping_sub(1);
    heap.set_word(stack, depth, sites.decrement);
    let time = host.timestamp(heap, sites.clock);
    let profile = heap.word(slot, sites.profile);
    let [stack_site, depth_site, high_site, low_site, write_low, write_high] = sites.first;
    let stack = heap.word(profile.wrapping_add(0xc), stack_site);
    let depth = heap.word(stack, depth_site);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    let high = heap.word(entry.wrapping_add(4), high_site);
    let low = heap.word(entry, low_site);
    let elapsed = time.wrapping_sub(u64::from(low) | (u64::from(high) << 32));
    heap.set_word(entry, elapsed as u32, write_low);
    heap.set_word(entry.wrapping_add(4), (elapsed >> 32) as u32, write_high);

    let profile = if sites.reread {
        heap.word(slot, 0x204a)
    } else {
        profile
    };
    let [stack_site, depth_site, low_site, nested_low_site, nested_high_site, high_site] =
        sites.second;
    let stack = heap.word(profile.wrapping_add(0xc), stack_site);
    let depth = heap.word(stack, depth_site);
    let entry = stack.wrapping_add(depth.wrapping_mul(8)).wrapping_add(8);
    let low = heap.word(entry, low_site);
    let nested_low = heap.word(entry.wrapping_add(8), nested_low_site);
    let nested_high = heap.word(entry.wrapping_add(12), nested_high_site);
    let high = heap.word(entry.wrapping_add(4), high_site);
    let exclusive = (u64::from(low) | (u64::from(high) << 32))
        .wrapping_sub(u64::from(nested_low) | (u64::from(nested_high) << 32));
    let [low_site, write_low, high_site, write_high] = sites.total;
    let (low, carry) = heap
        .word(profile, low_site)
        .overflowing_add(exclusive as u32);
    heap.set_word(profile, low, write_low);
    let high = heap
        .word(profile.wrapping_add(4), high_site)
        .wrapping_add((exclusive >> 32) as u32)
        .wrapping_add(u32::from(carry));
    heap.set_word(profile.wrapping_add(4), high, write_high);
    high
}

pub(super) fn leave(
    heap: &mut Heap,
    slot: u32,
    null: bool,
    host: &mut impl SystemUpdateHost,
) -> u32 {
    let sites = if null {
        FinishSites {
            check: 0x1fa99,
            stack: 0x1faa6,
            decrement: 0x1faa9,
            clock: 0x1faab,
            ..NORMAL
        }
    } else {
        FinishSites {
            check: 0x1fad7,
            stack: 0x1fae0,
            decrement: 0x1fae3,
            clock: 0x1fae5,
            ..NORMAL
        }
    };
    finish(heap, slot, sites, host)
}

pub(super) fn unwind(heap: &mut Heap, slot: u32, host: &mut impl SystemUpdateHost) {
    finish(heap, slot, UNWIND, host);
}
