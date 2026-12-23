use fparkan_x87::ngi32::{
    construct::{free_block, malloc_block, CtorCom},
    driver::{delete_block, new_block, Heap},
};

#[derive(Default)]
pub struct ShaderGlobals {
    pub module_719f0: u32,
    pub object_72068: u32,
    pub created_7206c: u8,
}

// Terrain.dll RVA 0x2d130.
pub fn create_shader_2d130(
    heap: &mut Heap,
    com: &mut impl CtorCom,
    globals: &mut ShaderGlobals,
    _args: [u32; 4],
    stack_minus_30: &mut Option<u32>,
) -> u32 {
    if globals.created_7206c != 0 {
        return globals.object_72068;
    }
    globals.created_7206c = 1;
    let p = new_block(heap, com, 0xb8, 0x2d171);
    let object = if p != 0 {
        // The previous 0x57f14 -> 0x5887f call leaves its return address
        // (normalized to the Terrain.dll image) at the constructor's ESP-0x10.
        construct_2d1b0(heap, com, p, 0x10057f1f, stack_minus_30)
    } else {
        0
    };
    globals.object_72068 = object;
    object
}

// Terrain.dll RVA 0x2d1b0.
pub fn construct_2d1b0(
    heap: &mut Heap,
    com: &mut impl CtorCom,
    this: u32,
    stack_minus_10: u32,
    stack_minus_30: &mut Option<u32>,
) -> u32 {
    // PUSH 0x640 @0x2d1cd: after returning through 0x2d130, World3D
    // 0x14980 and query(4), 0x2d3f0 reads this word as temp[2] in the
    // 0x2a6f0 call from 0x27d7f.
    let size = 0x640;
    *stack_minus_30 = Some(size);
    heap.set_word(this, 0x100645e0, 0x2d1d6);
    heap.set_word(this.wrapping_add(4), 0x100652ac, 0x2d1dc);
    let p = new_block(heap, com, size, 0x2d1e3);
    heap.set_word(this.wrapping_add(0x08), p, 0x2d1ef);
    heap.set_word(this.wrapping_add(0x10), 0xc8, 0x2d1f2);
    heap.set_word(this.wrapping_add(0x0c), 0, 0x2d1f5);
    let p = new_block(heap, com, 0x960, 0x2d201);
    heap.set_word(this.wrapping_add(0x14), p, 0x2d206);
    heap.set_word(this.wrapping_add(0x1c), 0xc8, 0x2d209);
    heap.set_word(this.wrapping_add(0x18), 0, 0x2d20c);
    let p = new_block(heap, com, 0x320, 0x2d219);
    heap.set_word(this.wrapping_add(0x20), p, 0x2d223);
    heap.set_word(this.wrapping_add(0x28), 0xc8, 0x2d226);
    heap.set_word(this.wrapping_add(0x24), 0, 0x2d229);
    let raw = malloc_block(heap, com, 0x1910, 0x2d22c);
    let aligned = raw.wrapping_add(0x10) & !15;
    assert_ne!(raw, 0, "Terrain.dll RVA 0x2d253: null allocation");
    heap.set_word(aligned.wrapping_sub(4), raw, 0x2d253);
    heap.set_word(this.wrapping_add(0x2c), aligned, 0x2d25b);
    heap.set_word(this.wrapping_add(0x34), 0xc8, 0x2d262);
    heap.set_word(this.wrapping_add(0x30), 0, 0x2d265);
    heap.set_word(this.wrapping_add(0x3c), 0, 0x2d268);
    heap.set_word(this.wrapping_add(0x38), 0x100647e4, 0x2d26b);
    heap.set_word(this.wrapping_add(0x68), 0x100647e4, 0x2d26e);
    heap.set_word(this.wrapping_add(0x6c), 0, 0x2d274);
    heap.set_word(this, 0x100652a4, 0x2d277);
    heap.set_word(this.wrapping_add(4), 0x1006527c, 0x2d27d);
    heap.set_word(this.wrapping_add(0x4c), 0x3e4ccccd, 0x2d284);
    heap.set_word(this.wrapping_add(0x50), 0x3e4ccccd, 0x2d28d);
    heap.set_word(this.wrapping_add(0x54), 0x3e4ccccd, 0x2d294);
    heap.set_word(this.wrapping_add(0x58), stack_minus_10, 0x2d297);
    let v = heap.word(this.wrapping_add(0x40), 0x2d29a);
    heap.set_word(this.wrapping_add(0x40), v & !2, 0x2d2a2);
    heap.set_word(this.wrapping_add(0x40), (v & !2) & !1, 0x2d2a8);
    heap.set_word(this.wrapping_add(0x48), 1, 0x2d2ab);
    heap.set_word(this.wrapping_add(0x5c), 0, 0x2d2b2);
    heap.set_word(this.wrapping_add(0x44), 0x42c80000, 0x2d2b5);
    let w = heap.word(this.wrapping_add(0x40), 0x2d2bc) | 8;
    heap.set_word(this.wrapping_add(0x40), w, 0x2d2c5);
    heap.set_word(this.wrapping_add(0x40), w | 4, 0x2d2ce);
    this
}

// Terrain.dll RVA 0x2d390.
pub fn query_2d390(this: u32, id: u32, out: Option<&mut u32>) -> u32 {
    let rva = if id == 0 {
        if this != 0 {
            0x2d3ce
        } else {
            0x2d3de
        }
    } else if id == 4 {
        if this != 0 {
            0x2d3a9
        } else {
            0x2d3b9
        }
    } else {
        return 0;
    };
    *out.unwrap_or_else(|| panic!("Terrain.dll RVA {rva:#x}: null output slot")) =
        if this != 0 { this.wrapping_add(4) } else { 0 };
    1
}

// Terrain.dll RVA 0x2d330.
pub fn destroy_2d330(heap: &mut Heap, com: &mut impl CtorCom, this: u32) {
    heap.set_word(this, 0x100652a4, 0x2d338);
    heap.set_word(this.wrapping_add(4), 0x1006527c, 0x2d33e);
    heap.set_word(this.wrapping_add(0x68), 0x100647e4, 0x2d345);
    heap.set_word(this.wrapping_add(0x38), 0x100647e4, 0x2d348);
    let p = heap.word(this.wrapping_add(0x2c), 0x2d34b);
    if p != 0 {
        let raw = heap.word(p.wrapping_sub(4), 0x2d352);
        free_block(heap, com, raw, 0x2d356);
    }
    for (field, read, call) in [
        (0x20, 0x2d35e, 0x2d366),
        (0x14, 0x2d36e, 0x2d376),
        (0x08, 0x2d37e, 0x2d386),
    ] {
        let p = heap.word(this.wrapping_add(field), read);
        if p != 0 {
            delete_block(heap, com, p, call);
        }
    }
}

// Terrain.dll RVA 0x2d310.
pub fn release_2d310(heap: &mut Heap, com: &mut impl CtorCom, this: u32) -> u32 {
    if this != 0 {
        destroy_2d330(heap, com, this);
        delete_block(heap, com, this, 0x2d31d);
    }
    0
}

// Terrain.dll RVA 0xe820.
pub fn dll_main_e820(
    heap: &mut Heap,
    com: &mut impl CtorCom,
    globals: &mut ShaderGlobals,
    module: u32,
    reason: u32,
    _reserved: u32,
) -> u32 {
    if reason == 1 {
        globals.module_719f0 = module;
    } else if reason == 0 && globals.created_7206c != 0 {
        let object = globals.object_72068;
        assert_ne!(object, 0, "Terrain.dll RVA 0xe84c: null shader object");
        assert_eq!(
            heap.word(object, 0xe84c),
            0x100652a4,
            "Terrain.dll RVA 0xe84e: unsupported shader vtable"
        );
        release_2d310(heap, com, object);
        globals.created_7206c = 0;
    }
    1
}

// Terrain.dll RVA 0x2d2f0.
pub fn query_2d2f0(heap: &Heap, interface: u32, id: u32, out: Option<&mut u32>) -> u32 {
    let base = interface.wrapping_sub(4);
    assert_eq!(
        heap.word(base, 0x2d2f0),
        0x100652a4,
        "Terrain.dll RVA 0x2d2fc: unsupported shader vtable"
    );
    query_2d390(base, id, out)
}

// Terrain.dll RVA 0x2d2e0.
pub fn release_2d2e0(heap: &mut Heap, com: &mut impl CtorCom, interface: u32) -> u32 {
    let base = interface.wrapping_sub(4);
    assert_eq!(
        heap.word(base, 0x2d2e0),
        0x100652a4,
        "Terrain.dll RVA 0x2d2e6: unsupported shader vtable"
    );
    release_2d310(heap, com, base)
}
