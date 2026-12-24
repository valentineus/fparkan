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

// Terrain.dll RVA 0x30640 @0x3076b..0x308a7. Выбор страницы после LOD.
pub(super) fn select_3076b(
    heap: &mut Heap,
    rng: &mut NativeRng,
    this: u32,
    owner: u32,
    aux: u32,
    lod: u32,
    globals: &[u32; 36],
    sp: u32,
    index: &mut u32,
    again: &mut u8,
    phase: &mut u32,
) -> (u32, Option<u32>) {
    if lod == 8 {
        heap.set_byte(this.wrapping_add(0xd30), 0, 0x30771);
        return (lod, None);
    }

    let base = this.wrapping_add(0xd38);
    let phase_va = sp.wrapping_add(0x34);
    let again_va = sp.wrapping_add(0x13);
    let index_va = sp.wrapping_add(0x38);
    let (first, last, limit) = if lod != 0 && lod != 1 {
        // @0x307ab: сначала страницы 12..27.
        (12, 27, 6)
    } else {
        // @0x307e3: сначала страницы 0..11.
        (0, 11, 6)
    };
    let (mut eax, _, _) = search_30be0(
        heap, rng, base, owner, first, last, limit, index, again, phase, again_va, phase_va,
        index_va,
    );
    if eax & 255 == 0 {
        // @0x30804: запасной диапазон зависит от LOD.
        let (first, last, limit) = if lod != 0 && lod != 1 {
            (0, 27, 6)
        } else {
            (12, 27, 1)
        };
        (eax, _, _) = search_30be0(
            heap, rng, base, owner, first, last, limit, index, again, phase, again_va, phase_va,
            index_va,
        );
        if eax & 255 == 0 {
            heap.set_byte(this.wrapping_add(0xd30), eax as u8, 0x3080e);
            return (eax, None);
        }
    }

    if *again != 0 {
        let kind = heap.word(this.wrapping_add(0xd28), 0x30828);
        let mut mask = if kind == 4 { globals[12] } else { globals[18] };
        if mask == 2 {
            mask = 3;
        }
        let tick = heap.word(this.wrapping_add(0xbd0), 0x30847);
        let skip = u8::from((tick & mask) != (*phase & mask));
        heap.set_byte(this.wrapping_add(0x1588), skip, 0x3085a);
    } else {
        heap.set_byte(this.wrapping_add(0x1588), 0, 0x30862);
    }
    heap.set_word(this.wrapping_add(0xd2c), *index, 0x3086d);
    let count = heap.word(this.wrapping_add(0xd34), 0x30879);
    heap.set_word(this.wrapping_add(0xd34), count.wrapping_add(1), 0x30880);
    heap.set_byte(this.wrapping_add(0xd30), 1, 0x3088d);
    heap.set_word(this.wrapping_add(0xcdc), aux, 0x30894);
    let esi = base.wrapping_add(index.wrapping_mul(0x4c));
    (aux, Some(esi))
}

#[cfg(test)]
mod tests;
