//! Terrain face decoding and its x87 plane calculation.

use crate::{ngi32::driver::Heap, X87Stack};

/// Values of Terrain.dll's initialized packed normal and texture scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceScales {
    pub uv: u32,
    pub normal_i8: u32,
    pub normal_i16: u32,
}

/// FILD, FMUL and FSTP used by the face decoder.
pub fn scale_face_component_10910(stack: &mut X87Stack, value: i32, scale: u32) -> u32 {
    stack.fild_m32(value);
    stack.fmul_m32(scale);
    stack.fstp_m32()
}

fn plane_offset_from(
    stack: &mut X87Stack,
    mut normal: impl FnMut(usize) -> u32,
    mut position: impl FnMut(usize) -> u32,
) -> u32 {
    stack.fld_m32(normal(2));
    stack.fmul_m32(position(2));
    stack.fld_m32(normal(1));
    stack.fmul_m32(position(1));
    stack.faddp_st1();
    stack.fld_m32(normal(0));
    stack.fmul_m32(position(0));
    stack.faddp_st1();
    stack.fchs();
    stack.fstp_m32()
}

/// Terrain.dll RVA 0x10a4b. The dot product is evaluated in Z, Y, X order.
pub fn face_plane_offset_10a4b(stack: &mut X87Stack, normal: [u32; 3], position: [u32; 3]) -> u32 {
    plane_offset_from(stack, |i| normal[i], |i| position[i])
}

/// Decode the signed face normal and calculate its plane offset.
pub fn decode_face_plane_10910(
    stack: &mut X87Stack,
    packed: [i16; 3],
    scale: u32,
    position: [u32; 3],
) -> ([u32; 3], u32) {
    let normal = packed.map(|n| scale_face_component_10910(stack, i32::from(n), scale));
    let offset = face_plane_offset_10a4b(stack, normal, position);
    (normal, offset)
}

fn read_u16(heap: &Heap, address: u32, rva: u32) -> u16 {
    u16::from_le_bytes([
        heap.byte(address, rva),
        heap.byte(address.wrapping_add(1), rva),
    ])
}

fn read_u32(heap: &Heap, address: u32, rva: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| {
        heap.byte(address.wrapping_add(i as u32), rva)
    }))
}

fn write_u32(heap: &mut Heap, address: u32, value: u32, rva: u32) {
    if let Err(fault) = heap.try_store_u32(address, value) {
        panic!("Terrain.dll RVA {rva:#x}: write to unmapped address {fault:#x}");
    }
}

fn indexed(base: u32, index: u16, stride: u32) -> u32 {
    base.wrapping_add(u32::from(index).wrapping_mul(stride))
}

fn face_index(heap: &Heap, face: u32, i: u32, rva: u32) -> u16 {
    read_u16(heap, face.wrapping_add(8 + 2 * i), rva)
}

fn group_address(heap: &Heap, group: u32, field: u32, index: u16, rva: u32) -> u32 {
    let base = read_u32(heap, group.wrapping_add(field), rva);
    let stride = read_u32(heap, group.wrapping_add(field + 4), rva);
    indexed(base, index, stride)
}

fn packed_normal(
    stack: &mut X87Stack,
    heap: &Heap,
    address: u32,
    scale: u32,
    rva: u32,
    first: bool,
) -> [u32; 3] {
    for i in 0..3 {
        let value = heap.byte(address.wrapping_add(i), rva) as i8;
        stack.fild_m32(i32::from(value));
    }
    stack.fmul_m32(scale);
    let z = stack.fstp_m32();
    stack.fmul_m32(scale);
    let y = stack.fstp_m32();
    let x = if first {
        stack.fld_m32(scale);
        stack.fmul_st0_st1();
        let x = stack.fstp_m32();
        stack.fstp_st0();
        x
    } else {
        stack.fmul_m32(scale);
        stack.fstp_m32()
    };
    [x, y, z]
}

/// Terrain.dll RVA 0x10910. The returned address points at `this + 0x18`.
/// `ordinal` indexes the eight-byte face directory. All omitted flag bits
/// leave their corresponding scratch fields unchanged.
pub fn face_10910(
    heap: &mut Heap,
    stack: &mut X87Stack,
    this: u32,
    ordinal: u32,
    flags: u32,
    scales: FaceScales,
) -> u32 {
    if ordinal >= read_u32(heap, this.wrapping_add(0x140), 0x10917) {
        return 0;
    }
    let directory = read_u32(heap, this.wrapping_add(0x13c), 0x10929);
    let entry = directory.wrapping_add(ordinal.wrapping_mul(8));
    let face = read_u32(heap, entry, 0x1092f);
    if face < 0x1000 {
        return 0;
    }
    let group_index = u32::from(heap.byte(entry.wrapping_add(4), 0x1094a));
    let group = this
        .wrapping_add(0x14c)
        .wrapping_add(group_index.wrapping_mul(0xd4));
    write_u32(
        heap,
        this.wrapping_add(0x80),
        group.wrapping_add(0xc),
        0x1096b,
    );
    let face_flags = read_u32(heap, face, 0x10971);
    write_u32(heap, this.wrapping_add(0x54), face_flags, 0x10973);
    write_u32(heap, this.wrapping_add(0x84), face, 0x10976);

    if flags & 1 != 0 {
        for i in 0..3 {
            let index = face_index(heap, face, i, [0x10982, 0x10991, 0x109a2][i as usize]);
            let address = group_address(heap, group, 0xc, index, 0x10980);
            write_u32(
                heap,
                this.wrapping_add(0x18 + i * 4),
                address,
                0x1098e + i * 0x11,
            );
        }
    }
    if flags & 0x2000 != 0 {
        for i in 0..3 {
            let index = face_index(heap, face, i, 0x109b9 + i * 0x13);
            let address = group_address(heap, group, 0x64, index, 0x109b6);
            let word = read_u32(heap, address, 0x109c1 + i * 0x12);
            write_u32(
                heap,
                this.wrapping_add(0x74 + i * 4),
                word,
                0x109c6 + i * 0x13,
            );
        }
    }
    if flags & 2 != 0 {
        for i in 0..3 {
            let packed = read_u16(heap, face.wrapping_add(0x14 + 2 * i), 0x109f2 + 0x12 * i) as i16;
            let value = scale_face_component_10910(stack, i32::from(packed), scales.normal_i16);
            write_u32(
                heap,
                this.wrapping_add(0x7b0c + 4 * i),
                value,
                0x10a04 + 0x16 * i,
            );
        }
        let normal = read_u32(heap, this.wrapping_add(0x34), 0x10a46);
        let index = face_index(heap, face, 0, 0x10a3c);
        let position = group_address(heap, group, 0xc, index, 0x10a40);
        let offset = plane_offset_from(
            stack,
            |i| read_u32(heap, normal.wrapping_add(i as u32 * 4), 0x10a4b),
            |i| read_u32(heap, position.wrapping_add(i as u32 * 4), 0x10a4e),
        );
        write_u32(heap, this.wrapping_add(0x38), offset, 0x10a61);
    }
    if flags & 0x40 != 0 {
        for i in 0..3 {
            let index = face_index(heap, face, i, 0x10a72 + 0xa0 * i);
            let address = group_address(heap, group, 0x14, index, 0x10a6f);
            let normal = packed_normal(stack, heap, address, scales.normal_i8, 0x10a7a, i == 0);
            for (axis, word) in normal.into_iter().enumerate() {
                write_u32(
                    heap,
                    this.wrapping_add(0x7a00 + i * 0xc + axis as u32 * 4),
                    word,
                    0x10acb,
                );
            }
        }
    }
    if flags & 4 != 0 {
        for (i, offset) in [0xe, 0x10, 0x12].into_iter().enumerate() {
            let value = read_u16(heap, face.wrapping_add(offset), 0x10bcc + i as u32 * 0x1a);
            let value = if value == u16::MAX {
                u32::MAX
            } else {
                u32::from(value)
            };
            write_u32(
                heap,
                this.wrapping_add(0x3c + i as u32 * 4),
                value,
                0x10bd9 + i as u32 * 0x1a,
            );
        }
        for i in 0..3 {
            let packed = heap.byte(face.wrapping_add(0x1a), 0x10c14 + i * 0xc);
            write_u32(
                heap,
                this.wrapping_add(0x48 + i * 4),
                u32::from((packed >> (i * 2)) & 3),
                0x10c1a + i * 0xc,
            );
        }
    }
    if flags & 0x100 != 0 {
        let material = heap.byte(face.wrapping_add(4), 0x10c3c);
        write_u32(heap, this.wrapping_add(0x30), u32::from(material), 0x10c3f);
        let extra = heap.byte(face.wrapping_add(5), 0x10c42);
        heap.set_byte(this.wrapping_add(0x70), extra, 0x10c45);
    }
    if flags & 8 != 0 {
        let material = heap.byte(face.wrapping_add(4), 0x10c55);
        write_u32(heap, this.wrapping_add(0x30), u32::from(material), 0x10c58);
        let extra = heap.byte(face.wrapping_add(5), 0x10c5b);
        heap.set_byte(this.wrapping_add(0x70), extra, 0x10c5e);
        for (set, field) in [0x2c, 0x34].into_iter().enumerate() {
            for corner in 0..3 {
                let index = face_index(heap, face, corner, 0x10c63);
                let address = group_address(heap, group, field, index, 0x10c67);
                for axis in 0..2 {
                    let packed = read_u16(heap, address.wrapping_add(2 * axis), 0x10c6e);
                    let value = scale_face_component_10910(stack, i32::from(packed), scales.uv);
                    write_u32(
                        heap,
                        this.wrapping_add(0x7b18 + set as u32 * 0x18 + corner * 8 + axis * 4),
                        value,
                        0x10c86,
                    );
                }
            }
        }
    }
    this.wrapping_add(0x18)
}
