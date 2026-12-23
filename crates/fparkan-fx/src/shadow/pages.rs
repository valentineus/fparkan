use crate::environment::NativeRng;
use fparkan_x87::ngi32::driver::Heap;

// Terrain.dll RVA 0x30be0. Поиск страницы тени, повтор, свободное место или замена.
pub(super) fn search_30be0(
    heap: &mut Heap,
    rng: &mut NativeRng,
    base: u32,
    owner: u32,
    first: u32,
    last: u32,
    limit: u32,
    index: &mut u32,
    again: &mut u8,
    phase: &mut u32,
    again_va: u32,
    phase_va: u32,
    edx: u32,
) -> (u32, u32, u32) {
    if (first as i32) > (last as i32) {
        return (first & !255, base, edx);
    }

    let mut i = first;
    loop {
        assert!(
            i < 28,
            "Terrain.dll RVA 0x30c08: индекс страницы за границей таблицы {i:#x}"
        );
        let p = base.wrapping_add(i.wrapping_mul(0x4c));
        if heap.word(p, 0x30c08) == owner {
            heap.set_word(p.wrapping_add(4), 0, 0x30c56);
            *index = i;
            *again = 1;
            *phase = heap.word(p.wrapping_add(0x48), 0x30c6a);
            return ((again_va & !255) | 1, *phase, phase_va);
        }
        if i == last {
            break;
        }
        i = i.wrapping_add(1);
    }

    let mut best = u32::MAX;
    let mut maximum = limit;
    let mut i = first;
    let eax = loop {
        let p = base.wrapping_add(i.wrapping_mul(0x4c));
        if heap.word(p, 0x30c2a) == 0 {
            heap.set_word(p, owner, 0x30c81);
            heap.set_word(p.wrapping_add(4), 0, 0x30c83);
            let random = u32::from(rng.next_u15());
            heap.set_word(p.wrapping_add(0x48), random, 0x30c93);
            *index = i;
            *again = 0;
            *phase = heap.word(p.wrapping_add(0x48), 0x30ca3);
            return ((again_va & !255) | 1, *phase, phase_va);
        }
        let age = heap.word(p.wrapping_add(4), 0x30c31);
        if (age as i32) >= (maximum as i32) {
            maximum = age;
            best = i;
        }
        if i == last {
            break age;
        }
        i = i.wrapping_add(1);
    };

    if best == u32::MAX {
        return (
            eax & !255,
            maximum,
            base.wrapping_add(last.wrapping_add(1).wrapping_mul(0x4c))
                .wrapping_add(4),
        );
    }

    let p = base.wrapping_add(best.wrapping_mul(0x4c));
    heap.set_word(p, owner, 0x30ccc);
    heap.set_word(p.wrapping_add(4), 0, 0x30cce);
    let random = u32::from(rng.next_u15());
    heap.set_word(p.wrapping_add(0x48), random, 0x30cde);
    *index = best;
    *again = 0;
    *phase = heap.word(p.wrapping_add(0x48), 0x30cee);
    ((phase_va & !255) | 1, again_va, *phase)
}

#[cfg(test)]
mod tests;
