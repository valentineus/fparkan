use crate::{fadd, fcos, fdiv, fild32, fistp64, fld32, fmul, fsin, fst32};

pub const IMAGE_SIZE: usize = 100_976;
pub const HEAP_START: usize = 0x18b0;

const HALF_PI: f32 = f32::from_bits(0x3fc9_0fdb);
const TWO_PI: f32 = f32::from_bits(0x40c9_0fdb);

fn write_u32(memory: &mut [u8], offset: usize, value: u32) {
    memory[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn write_floats(memory: &mut [u8], offset: usize, values: &[f32]) {
    for (index, value) in values.iter().enumerate() {
        write_u32(memory, offset + index * 4, value.to_bits());
    }
}

fn write_stream(memory: &mut [u8], offset: usize, pointer: usize, stride: u32) {
    write_u32(memory, offset, pointer as u32);
    write_u32(memory, offset + 4, stride);
}

fn write_color(memory: &mut [u8], offset: usize) {
    let intensity = fistp64(fld32(127.0)) as u8;
    memory[offset..offset + 3].copy_from_slice(&[0, 0, intensity]);
}

fn write_uv(memory: &mut [u8], xyz: usize, uv: usize, count: usize) {
    let one = fld32(1.0);
    let half = fld32(0.5);
    for vertex in 0..count {
        for axis in 0..2 {
            let source = xyz + vertex * 12 + axis * 4;
            let component = f32::from_le_bytes(memory[source..source + 4].try_into().unwrap());
            let coordinate = fst32(fmul(fadd(fld32(component), one), half));
            write_u32(memory, uv + vertex * 8 + axis * 4, coordinate.to_bits());
        }
    }
}

/// Terrain.dll RVA 0x18190.
pub fn cap(
    memory: &mut [u8],
    alloc: &mut impl FnMut(usize) -> usize,
    sectors: i32,
    rings: i32,
    sector: i32,
    streams: [usize; 3],
) -> u32 {
    let xyz = alloc(36);
    write_stream(memory, streams[0], xyz, 12);
    let color = alloc(4);
    write_stream(memory, streams[1], color, 0);
    let uv = alloc(24);
    write_stream(memory, streams[2], uv, 8);

    let theta = fdiv(fld32(HALF_PI), fild32(rings));
    write_floats(memory, xyz, &[0.0, 0.0, 1.0]);
    let sectors = fild32(sectors);
    let two_pi = fld32(TWO_PI);
    let phi0 = fst32(fdiv(fmul(fild32(sector), two_pi), sectors));
    let phi1 = fst32(fdiv(fmul(fild32(sector.wrapping_add(1)), two_pi), sectors));
    let radius = fld32(fst32(fsin(theta)));
    let z = fcos(theta);
    for (index, phi) in [phi1, phi0].into_iter().enumerate() {
        let phi = fld32(phi);
        let x = fst32(fmul(fsin(phi), radius));
        let y = fst32(fmul(fcos(phi), radius));
        write_floats(memory, xyz + (index + 1) * 12, &[x, y, fst32(z)]);
    }

    write_color(memory, color);
    write_uv(memory, xyz, uv, 3);
    xyz as u32
}

/// Terrain.dll RVA 0x18310.
pub fn quad(
    memory: &mut [u8],
    alloc: &mut impl FnMut(usize) -> usize,
    sectors: i32,
    rings: i32,
    sector: i32,
    ring: i32,
    streams: [usize; 3],
) -> u32 {
    let xyz = alloc(48);
    write_stream(memory, streams[0], xyz, 12);
    let color = alloc(4);
    write_stream(memory, streams[1], color, 0);
    let uv = alloc(32);
    write_stream(memory, streams[2], uv, 8);

    let rings = fild32(rings);
    let half_pi = fld32(HALF_PI);
    let a = fst32(fdiv(fmul(fild32(ring), half_pi), rings));
    let b = fst32(fdiv(fmul(fild32(ring.wrapping_add(1)), half_pi), rings));
    let sectors = fild32(sectors);
    let two_pi = fld32(TWO_PI);
    let phi0 = fst32(fdiv(fmul(fild32(sector), two_pi), sectors));
    let phi1 = fst32(fdiv(fmul(fild32(sector.wrapping_add(1)), two_pi), sectors));

    let radius_a = fsin(fld32(a));
    let z_a = fcos(fld32(a));
    let radius_b = fld32(fst32(fsin(fld32(b))));
    let z_b = fst32(fcos(fld32(b)));
    let sin1 = fld32(fst32(fsin(fld32(phi1))));
    let cos1 = fld32(fst32(fcos(fld32(phi1))));
    let sin0 = fld32(fst32(fsin(fld32(phi0))));
    let cos0 = fld32(fst32(fcos(fld32(phi0))));

    write_floats(
        memory,
        xyz,
        &[
            fst32(fmul(sin1, radius_a)),
            fst32(fmul(cos1, radius_a)),
            fst32(z_a),
        ],
    );
    write_u32(memory, xyz + 36, fst32(fmul(sin0, radius_a)).to_bits());
    write_u32(memory, xyz + 20, z_b.to_bits());
    write_u32(memory, xyz + 32, z_b.to_bits());
    write_floats(memory, xyz + 40, &[fst32(fmul(cos0, radius_a)), fst32(z_a)]);
    write_floats(
        memory,
        xyz + 12,
        &[fst32(fmul(sin1, radius_b)), fst32(fmul(cos1, radius_b))],
    );
    write_floats(
        memory,
        xyz + 24,
        &[fst32(fmul(sin0, radius_b)), fst32(fmul(cos0, radius_b))],
    );

    write_color(memory, color);
    write_uv(memory, xyz, uv, 4);
    xyz as u32
}

/// Terrain.dll RVA 0x18520.
pub fn initialize(memory: &mut [u8], alloc: &mut impl FnMut(usize) -> usize) -> u32 {
    const SECTORS: [i32; 12] = [8, 6, 5, 4, 16, 12, 10, 8, 24, 20, 16, 10];
    const RINGS: [i32; 12] = [3, 3, 2, 1, 6, 5, 4, 3, 9, 8, 6, 4];
    const UV_EDGE: f32 = f32::from_bits(0x3f7d_70a4);

    write_floats(
        memory,
        0x168c,
        &[
            -0.5, 0.5, 0.0, -0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.5, 0.5, 0.0,
        ],
    );
    write_floats(
        memory,
        0x16bc,
        &[0.0, UV_EDGE, 0.0, 0.0, UV_EDGE, 0.0, UV_EDGE, UV_EDGE],
    );
    write_color(memory, 0x16dc);
    write_u32(memory, 0x16e0, 0xffff_ffff);
    write_u32(memory, 0x16e4, 0xff00_0000);
    write_floats(memory, 0x1672, &[0.5, UV_EDGE, 0.0, 0.0, UV_EDGE, 0.0]);
    for (index, value) in [0_u16, 1, 2, 2, 3, 0].into_iter().enumerate() {
        let offset = 0x16e8 + index * 2;
        memory[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
    }
    for (index, (pointer, stride)) in [
        (0x1672, 8),
        (0x168c, 12),
        (0x16dc, 0),
        (0x16bc, 8),
        (0x16e0, 0),
        (0x16e4, 0),
    ]
    .into_iter()
    .enumerate()
    {
        write_stream(memory, 0x16f4 + index * 8, pointer, stride);
    }

    for mode in 0..3 {
        for category in 0..4 {
            let index = mode * 4 + category;
            let sectors = SECTORS[index];
            let rings = RINGS[index];
            let quads = (rings - 1) * sectors;
            write_u32(memory, 0x1760 + index * 4, sectors as u32);
            write_u32(memory, 0x1730 + index * 4, quads as u32);

            let mut quad_streams = [0; 3];
            let mut cap_streams = [0; 3];
            for (column, stream) in quad_streams.iter_mut().enumerate() {
                *stream = alloc(quads as usize * 8);
                write_u32(memory, 0x1790 + column * 0x30 + index * 4, *stream as u32);
            }
            for (column, stream) in cap_streams.iter_mut().enumerate() {
                *stream = alloc(sectors as usize * 8);
                write_u32(
                    memory,
                    0x1790 + (column + 3) * 0x30 + index * 4,
                    *stream as u32,
                );
            }

            for sector in 0..sectors {
                let offset = sector as usize * 8;
                cap(
                    memory,
                    alloc,
                    sectors,
                    rings,
                    sector,
                    cap_streams.map(|stream| stream + offset),
                );
                for ring in 1..rings {
                    let offset = (sector * (rings - 1) + ring - 1) as usize * 8;
                    quad(
                        memory,
                        alloc,
                        sectors,
                        rings,
                        sector,
                        ring,
                        quad_streams.map(|stream| stream + offset),
                    );
                }
            }
        }
    }
    0
}
