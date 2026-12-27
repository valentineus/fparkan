//! The System height query and its x87 exception reports.

use crate::ngi32::driver::Heap;
use crate::X87Stack;

/// Stack arguments to the terrain query. The original leaves the final
/// four words uninitialized. A successful query writes the height to word 18.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemHeightLocal {
    pub words: [u32; 16],
    pub tail: [Option<u32>; 4],
}

/// External stream operations and the terrain's virtual height query.
pub trait SystemHeightHost {
    fn height_log(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        rva: u32,
        receiver: u32,
        argument: u32,
        site: u32,
    ) -> u32;

    /// Slot +0x20, EDX=2. The three stack arguments point at words 0, 3
    /// and 11 of `local`. The returned height occupies word 18.
    fn terrain_height(
        &mut self,
        heap: &mut Heap,
        stack: &mut X87Stack,
        terrain: u32,
        method: u32,
        local: &mut SystemHeightLocal,
        site: u32,
    ) -> u32;
}

pub(crate) struct Report {
    pub(crate) sites: [u32; 6],
    pub(crate) text: [u32; 5],
    pub(crate) details: [(u32, u32, u32); 3],
}

const REPORTS: [Report; 3] = [
    Report {
        sites: [0x214eb, 0x214f2, 0x214f9, 0x21500, 0x21507, 0x2150e],
        text: [0x3f2d0, 0x3f2dc, 0x3f314, 0x6b6, 0x3f31c],
        details: [
            (0x21523, 0x2152a, 0x3f330),
            (0x2153f, 0x21546, 0x3f348),
            (0x2155b, 0x21562, 0x3f35c),
        ],
    },
    Report {
        sites: [0x21617, 0x2161e, 0x21625, 0x2162c, 0x21633, 0x2163a],
        text: [0x3f36c, 0x3f378, 0x3f3b0, 0x6c0, 0x3f3b8],
        details: [
            (0x2164f, 0x21656, 0x3f3cc),
            (0x2166b, 0x21672, 0x3f3e4),
            (0x21687, 0x2168e, 0x3f3f8),
        ],
    },
    Report {
        sites: [0x21702, 0x21709, 0x21710, 0x21717, 0x2171e, 0x21725],
        text: [0x3f408, 0x3f414, 0x3f44c, 0x6c7, 0x3f454],
        details: [
            (0x2173a, 0x21741, 0x3f468),
            (0x21756, 0x2175d, 0x3f480),
            (0x21772, 0x21779, 0x3f494),
        ],
    },
];

pub(crate) fn report_exceptions(
    heap: &mut Heap,
    stack: &mut X87Stack,
    image: u32,
    report: &Report,
    host: &mut impl SystemHeightHost,
) {
    let flags = stack.status & 0x3f;
    if flags == 0 {
        return;
    }
    // FNCLEX clears the exception flags, summary, stack fault and busy.
    stack.status &= !0x80ff;
    let selected = (flags & 1) | ((flags & 4) >> 1) | ((flags & 8) >> 1);
    if selected == 0 {
        return;
    }
    let mut stream = host.height_log(
        heap,
        stack,
        0x2d360,
        image.wrapping_add(0x43420),
        0,
        report.sites[0],
    );
    for (i, (rva, arg)) in [
        (0x2ced0, image.wrapping_add(report.text[0])),
        (0x2ced0, image.wrapping_add(report.text[1])),
        (0x2ced0, image.wrapping_add(report.text[2])),
        (0x2cfe0, report.text[3]),
        (0x2ced0, image.wrapping_add(report.text[4])),
    ]
    .into_iter()
    .enumerate()
    {
        stream = host.height_log(heap, stack, rva, stream, arg, report.sites[i + 1]);
    }
    for (i, &(open, write, text)) in report.details.iter().enumerate() {
        if selected & (1 << i) != 0 {
            let stream =
                host.height_log(heap, stack, 0x2d360, image.wrapping_add(0x43420), 0, open);
            host.height_log(
                heap,
                stack,
                0x2ced0,
                stream,
                image.wrapping_add(text),
                write,
            );
        }
    }
}

/// ArealMap.dll RVA 0x21490. The result is left in ST(0), including when
/// the terrain returns zero. The caller performs any m32 store.
pub fn system_height_21490(
    heap: &mut Heap,
    stack: &mut X87Stack,
    system: u32,
    point: [u32; 2],
    image: u32,
    host: &mut impl SystemHeightHost,
) {
    report_exceptions(heap, stack, image, &REPORTS[0], host);
    let mut local = SystemHeightLocal {
        words: [
            point[0],
            point[1],
            0x4cbe_bc20,
            10,
            0,
            0,
            0,
            0,
            0x400,
            0,
            0,
            0,
            0xffff_fffe,
            u32::MAX,
            u32::MAX,
            u32::MAX,
        ],
        tail: [None; 4],
    };
    report_exceptions(heap, stack, image, &REPORTS[1], host);
    let terrain = heap.word(system.wrapping_add(0x18), 0x21693);
    let table = heap.word(terrain, 0x2169f);
    let method = heap.word(table.wrapping_add(0x20), 0x216ac);
    let result = host.terrain_height(heap, stack, terrain, method, &mut local, 0x216ac);
    report_exceptions(heap, stack, image, &REPORTS[2], host);
    let bits = if result != 0 {
        local.tail[2].expect("ArealMap.dll RVA 0x21785: terrain did not write the height")
    } else {
        heap.word(image.wrapping_add(0x394fc), 0x2178f)
    };
    stack.fld_m32(bits);
}

#[cfg(test)]
mod tests;
