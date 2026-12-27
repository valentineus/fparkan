//! Terrain.dll +0x36d70. Erase one tree node and repair the red-black tree.

use super::{read, tree::advance_tree_37180, BuildingReleaseError};
use fparkan_x87::ngi32::driver::Heap;

// The RVA identifies the native instruction for a fault on this access.
fn write<E>(
    heap: &mut Heap,
    address: u32,
    value: u32,
    site: u32,
) -> Result<(), BuildingReleaseError<E>> {
    heap.try_store_u32(address, value)
        .map_err(|address| BuildingReleaseError::Access { site, address })
}

/// `iterator_slot` is the writable native argument slot (+8 on entry).
/// +0x37180 advances that slot before the original node is unlinked.
/// `out` receives the advanced iterator after +0x579c0 returns.
pub fn erase_tree_36d70<E>(
    heap: &mut Heap,
    image: u32,
    tree: u32,
    out: u32,
    iterator_slot: u32,
    mut free: impl FnMut(&mut Heap, u32, u32) -> Result<(), E>,
) -> Result<u32, BuildingReleaseError<E>> {
    macro_rules! r {
        ($address:expr, $site:expr) => {
            read(heap, $address, $site)?
        };
    }
    macro_rules! w {
        ($address:expr, $value:expr, $site:expr) => {
            write(heap, $address, $value, $site)?
        };
    }
    let nil_slot = image.wrapping_add(0x72698);
    let z = r!(iterator_slot, 0x36d76);
    advance_tree_37180(heap, image, iterator_slot)?;
    let left = r!(z, 0x36d84);
    let nil = r!(nil_slot, 0x36d86);
    let removed = z;
    let mut x;

    let mut successor = z;
    if left == nil {
        x = r!(z.wrapping_add(8), 0x36d94);
    } else {
        let right = r!(z.wrapping_add(8), 0x36db5);
        if right == nil {
            x = left;
        } else {
            successor = right;
            let mut child = r!(successor, 0x36dc0);
            while child != nil {
                successor = child;
                child = r!(successor, 0x36dc8);
            }
            x = r!(successor.wrapping_add(8), 0x36dce);
        }
    }

    if successor == z {
        // Replace z with its only child, including the shared nil node.
        let parent = r!(z.wrapping_add(4), 0x36d9b);
        w!(x.wrapping_add(4), parent, 0x36d9e);
        let header = r!(tree.wrapping_add(4), 0x36da1);
        if r!(header.wrapping_add(4), 0x36da4) == z {
            w!(header.wrapping_add(4), x, 0x36dad);
        } else {
            let parent = r!(z.wrapping_add(4), 0x36e36);
            if r!(parent, 0x36e39) == z {
                w!(parent, x, 0x36e3d);
            } else {
                w!(parent.wrapping_add(8), x, 0x36e41);
            }
        }
    } else {
        w!(left.wrapping_add(4), successor, 0x36dd9);
        let z_left = r!(z, 0x36ddc);
        w!(successor, z_left, 0x36dde);
        let z_right = r!(z.wrapping_add(8), 0x36de0);
        if successor == z_right {
            w!(x.wrapping_add(4), successor, 0x36de7);
        } else {
            let parent = r!(successor.wrapping_add(4), 0x36dec);
            w!(x.wrapping_add(4), parent, 0x36def);
            let parent = r!(successor.wrapping_add(4), 0x36df2);
            w!(parent, x, 0x36df5);
            let z_right = r!(z.wrapping_add(8), 0x36df7);
            w!(successor.wrapping_add(8), z_right, 0x36dfa);
            let z_right = r!(z.wrapping_add(8), 0x36dfd);
            w!(z_right.wrapping_add(4), successor, 0x36e00);
        }
        let header = r!(tree.wrapping_add(4), 0x36e03);
        if r!(header.wrapping_add(4), 0x36e06) == z {
            w!(header.wrapping_add(4), successor, 0x36e0b);
        } else {
            let parent = r!(z.wrapping_add(4), 0x36e10);
            if r!(parent, 0x36e13) == z {
                w!(parent, successor, 0x36e17);
            } else {
                w!(parent.wrapping_add(8), successor, 0x36e1b);
            }
        }
        let parent = r!(z.wrapping_add(4), 0x36e1e);
        w!(successor.wrapping_add(4), parent, 0x36e25);
        let z_color = r!(z.wrapping_add(0x20), 0x36e28);
        let s_color = r!(successor.wrapping_add(0x20), 0x36e2b);
        w!(successor.wrapping_add(0x20), z_color, 0x36e2e);
        w!(z.wrapping_add(0x20), s_color, 0x36e31);
    }

    // A transplanted successor leaves both extrema unchanged. The native
    // jump at +0x36e34 skips the endpoint checks in that case.
    if successor == z {
        // Refresh the header's extrema if z was either endpoint.
        let header = r!(tree.wrapping_add(4), 0x36e44);
        if r!(header, 0x36e47) == z {
            let nil = r!(nil_slot, 0x36e4b);
            let right = r!(z.wrapping_add(8), 0x36e51);
            if right == nil {
                let parent = r!(z.wrapping_add(4), 0x36e58);
                w!(header, parent, 0x36e5b);
            } else {
                let mut endpoint = x;
                let mut next = r!(endpoint, 0x36e5f);
                while next != nil {
                    endpoint = next;
                    next = r!(endpoint, 0x36e69);
                }
                w!(header, endpoint, 0x36e6f);
            }
        }
        let header = r!(tree.wrapping_add(4), 0x36e71);
        if r!(header.wrapping_add(8), 0x36e74) == z {
            let nil = r!(nil_slot, 0x36e79);
            if r!(z, 0x36e7f) == nil {
                let parent = r!(z.wrapping_add(4), 0x36e85);
                w!(header.wrapping_add(8), parent, 0x36e9c);
            } else {
                let mut endpoint = x;
                let mut next = r!(endpoint.wrapping_add(8), 0x36e8a);
                while next != nil {
                    endpoint = next;
                    next = r!(endpoint.wrapping_add(8), 0x36e95);
                }
                w!(header.wrapping_add(8), endpoint, 0x36e9c);
            }
        }
    }

    // A removed black node may leave a black-height deficit at x.
    if r!(removed.wrapping_add(0x20), 0x36ea8) == 1 {
        let header = r!(tree.wrapping_add(4), 0x36eb1);
        let mut at_root = x == r!(header.wrapping_add(4), 0x36eb4);
        while !at_root && r!(x.wrapping_add(0x20), 0x36ebf) == 1 {
            let parent = r!(x.wrapping_add(4), 0x36ec8);
            let parent_left = r!(parent, 0x36ecb);
            if x == parent_left {
                let mut sibling = r!(parent.wrapping_add(8), 0x36ed1);
                if r!(sibling.wrapping_add(0x20), 0x36ed4) == 0 {
                    w!(sibling.wrapping_add(0x20), 1, 0x36ed9);
                    let parent = r!(x.wrapping_add(4), 0x36edc);
                    w!(parent.wrapping_add(0x20), 0, 0x36edf);

                    // Rotate the parent to the left.
                    let parent = r!(x.wrapping_add(4), 0x36ee2);
                    let pivot = r!(parent.wrapping_add(8), 0x36ee5);
                    let middle = r!(pivot, 0x36ee8);
                    w!(parent.wrapping_add(8), middle, 0x36eea);
                    let middle = r!(pivot, 0x36eed);
                    if middle != r!(nil_slot, 0x36eef) {
                        w!(middle.wrapping_add(4), parent, 0x36ef7);
                    }
                    let grand = r!(parent.wrapping_add(4), 0x36efa);
                    w!(pivot.wrapping_add(4), grand, 0x36efd);
                    let header = r!(tree.wrapping_add(4), 0x36f00);
                    if parent == r!(header.wrapping_add(4), 0x36f03) {
                        w!(header.wrapping_add(4), pivot, 0x36f08);
                    } else {
                        let grand = r!(parent.wrapping_add(4), 0x36f0d);
                        if parent == r!(grand, 0x36f10) {
                            w!(grand, pivot, 0x36f14);
                        } else {
                            w!(grand.wrapping_add(8), pivot, 0x36f18);
                        }
                    }
                    w!(pivot, parent, 0x36f1b);
                    w!(parent.wrapping_add(4), pivot, 0x36f1d);
                    let parent = r!(x.wrapping_add(4), 0x36f20);
                    sibling = r!(parent.wrapping_add(8), 0x36f23);
                }
                let left = r!(sibling, 0x36f26);
                let left_black = r!(left.wrapping_add(0x20), 0x36f28) == 1;
                let both_black = if left_black {
                    let right = r!(sibling.wrapping_add(8), 0x36f31);
                    r!(right.wrapping_add(0x20), 0x36f34) == 1
                } else {
                    false
                };
                if both_black {
                    w!(sibling.wrapping_add(0x20), 0, 0x36fa9);
                    let header = r!(tree.wrapping_add(4), 0x36fac);
                    x = r!(x.wrapping_add(4), 0x36faf);
                    at_root = x == r!(header.wrapping_add(4), 0x36fb2);
                    continue;
                }
                let right = r!(sibling.wrapping_add(8), 0x36fc0);
                if r!(right.wrapping_add(0x20), 0x36fc3) == 1 {
                    let pivot = r!(sibling, 0x36fc8);
                    w!(pivot.wrapping_add(0x20), 1, 0x36fca);
                    let pivot = r!(sibling, 0x36fcd);
                    w!(sibling.wrapping_add(0x20), 0, 0x36fcf);

                    // Rotate the sibling to the right.
                    let middle = r!(pivot.wrapping_add(8), 0x36fd2);
                    w!(sibling, middle, 0x36fd5);
                    let middle = r!(pivot.wrapping_add(8), 0x36fd7);
                    if middle != r!(nil_slot, 0x36fda) {
                        w!(middle.wrapping_add(4), sibling, 0x36fe2);
                    }
                    let grand = r!(sibling.wrapping_add(4), 0x36fe5);
                    w!(pivot.wrapping_add(4), grand, 0x36fe8);
                    let header = r!(tree.wrapping_add(4), 0x36feb);
                    if sibling == r!(header.wrapping_add(4), 0x36fee) {
                        w!(header.wrapping_add(4), pivot, 0x36ff3);
                    } else {
                        let grand = r!(sibling.wrapping_add(4), 0x36ff8);
                        if sibling == r!(grand.wrapping_add(8), 0x36ffb) {
                            w!(grand.wrapping_add(8), pivot, 0x37000);
                        } else {
                            w!(grand, pivot, 0x37005);
                        }
                    }
                    w!(pivot.wrapping_add(8), sibling, 0x37007);
                    w!(sibling.wrapping_add(4), pivot, 0x3700a);
                    let parent = r!(x.wrapping_add(4), 0x3700d);
                    sibling = r!(parent.wrapping_add(8), 0x37010);
                }

                // Recolor and rotate the parent to the left.
                let parent = r!(x.wrapping_add(4), 0x37013);
                let color = r!(parent.wrapping_add(0x20), 0x37016);
                w!(sibling.wrapping_add(0x20), color, 0x37019);
                let parent = r!(x.wrapping_add(4), 0x3701c);
                w!(parent.wrapping_add(0x20), 1, 0x3701f);
                let child = r!(sibling.wrapping_add(8), 0x37022);
                w!(child.wrapping_add(0x20), 1, 0x37025);
                let parent = r!(x.wrapping_add(4), 0x37028);
                let pivot = r!(parent.wrapping_add(8), 0x3702b);
                let middle = r!(pivot, 0x3702e);
                w!(parent.wrapping_add(8), middle, 0x37030);
                let middle = r!(pivot, 0x37033);
                if middle != r!(nil_slot, 0x37035) {
                    w!(middle.wrapping_add(4), parent, 0x3703d);
                }
                let grand = r!(parent.wrapping_add(4), 0x37040);
                w!(pivot.wrapping_add(4), grand, 0x37043);
                let header = r!(tree.wrapping_add(4), 0x37046);
                if parent == r!(header.wrapping_add(4), 0x37049) {
                    w!(header.wrapping_add(4), pivot, 0x3704e);
                    w!(pivot, parent, 0x37051);
                } else {
                    let grand = r!(parent.wrapping_add(4), 0x37058);
                    if parent == r!(grand, 0x3705b) {
                        w!(grand, pivot, 0x3705f);
                        w!(pivot, parent, 0x37061);
                    } else {
                        w!(grand.wrapping_add(8), pivot, 0x37068);
                        w!(pivot, parent, 0x3706b);
                    }
                }
                w!(parent.wrapping_add(4), pivot, 0x37113);
                break;
            } else {
                // The mirrored cases use the left sibling.
                let mut sibling = parent_left;
                if r!(sibling.wrapping_add(0x20), 0x36f3f) == 0 {
                    w!(sibling.wrapping_add(0x20), 1, 0x36f44);
                    let parent = r!(x.wrapping_add(4), 0x36f47);
                    w!(parent.wrapping_add(0x20), 0, 0x36f4a);

                    // Rotate the parent to the right.
                    let parent = r!(x.wrapping_add(4), 0x36f4d);
                    let pivot = r!(parent, 0x36f50);
                    let middle = r!(pivot.wrapping_add(8), 0x36f52);
                    w!(parent, middle, 0x36f55);
                    let middle = r!(pivot.wrapping_add(8), 0x36f57);
                    if middle != r!(nil_slot, 0x36f5a) {
                        w!(middle.wrapping_add(4), parent, 0x36f62);
                    }
                    let grand = r!(parent.wrapping_add(4), 0x36f65);
                    w!(pivot.wrapping_add(4), grand, 0x36f68);
                    let header = r!(tree.wrapping_add(4), 0x36f6b);
                    if parent == r!(header.wrapping_add(4), 0x36f6e) {
                        w!(header.wrapping_add(4), pivot, 0x36f73);
                    } else {
                        let grand = r!(parent.wrapping_add(4), 0x36f78);
                        if parent == r!(grand.wrapping_add(8), 0x36f7b) {
                            w!(grand.wrapping_add(8), pivot, 0x36f80);
                        } else {
                            w!(grand, pivot, 0x36f85);
                        }
                    }
                    w!(pivot.wrapping_add(8), parent, 0x36f87);
                    w!(parent.wrapping_add(4), pivot, 0x36f8a);
                    let parent = r!(x.wrapping_add(4), 0x36f8d);
                    sibling = r!(parent, 0x36f90);
                }
                let right = r!(sibling.wrapping_add(8), 0x36f92);
                let right_black = r!(right.wrapping_add(0x20), 0x36f95) == 1;
                let both_black = if right_black {
                    let left = r!(sibling, 0x36f9e);
                    r!(left.wrapping_add(0x20), 0x36fa0) == 1
                } else {
                    false
                };
                if both_black {
                    w!(sibling.wrapping_add(0x20), 0, 0x36fa9);
                    let header = r!(tree.wrapping_add(4), 0x36fac);
                    x = r!(x.wrapping_add(4), 0x36faf);
                    at_root = x == r!(header.wrapping_add(4), 0x36fb2);
                    continue;
                }
                let left = r!(sibling, 0x37072);
                if r!(left.wrapping_add(0x20), 0x37074) == 1 {
                    let pivot = r!(sibling.wrapping_add(8), 0x37079);
                    w!(pivot.wrapping_add(0x20), 1, 0x3707c);
                    let pivot = r!(sibling.wrapping_add(8), 0x3707f);
                    w!(sibling.wrapping_add(0x20), 0, 0x37082);

                    // Rotate the sibling to the left.
                    let middle = r!(pivot, 0x37085);
                    w!(sibling.wrapping_add(8), middle, 0x37087);
                    let middle = r!(pivot, 0x3708a);
                    if middle != r!(nil_slot, 0x3708c) {
                        w!(middle.wrapping_add(4), sibling, 0x37094);
                    }
                    let grand = r!(sibling.wrapping_add(4), 0x37097);
                    w!(pivot.wrapping_add(4), grand, 0x3709a);
                    let header = r!(tree.wrapping_add(4), 0x3709d);
                    if sibling == r!(header.wrapping_add(4), 0x370a0) {
                        w!(header.wrapping_add(4), pivot, 0x370a5);
                    } else {
                        let grand = r!(sibling.wrapping_add(4), 0x370aa);
                        if sibling == r!(grand, 0x370ad) {
                            w!(grand, pivot, 0x370b1);
                        } else {
                            w!(grand.wrapping_add(8), pivot, 0x370b5);
                        }
                    }
                    w!(pivot, sibling, 0x370b8);
                    w!(sibling.wrapping_add(4), pivot, 0x370ba);
                    let parent = r!(x.wrapping_add(4), 0x370bd);
                    sibling = r!(parent, 0x370c0);
                }

                // Recolor and rotate the parent to the right.
                let parent = r!(x.wrapping_add(4), 0x370c2);
                let color = r!(parent.wrapping_add(0x20), 0x370c5);
                w!(sibling.wrapping_add(0x20), color, 0x370c8);
                let parent = r!(x.wrapping_add(4), 0x370cb);
                w!(parent.wrapping_add(0x20), 1, 0x370ce);
                let child = r!(sibling, 0x370d1);
                w!(child.wrapping_add(0x20), 1, 0x370d3);
                let parent = r!(x.wrapping_add(4), 0x370d6);
                let pivot = r!(parent, 0x370d9);
                let middle = r!(pivot.wrapping_add(8), 0x370db);
                w!(parent, middle, 0x370de);
                let middle = r!(pivot.wrapping_add(8), 0x370e0);
                if middle != r!(nil_slot, 0x370e3) {
                    w!(middle.wrapping_add(4), parent, 0x370eb);
                }
                let grand = r!(parent.wrapping_add(4), 0x370ee);
                w!(pivot.wrapping_add(4), grand, 0x370f1);
                let header = r!(tree.wrapping_add(4), 0x370f4);
                if parent == r!(header.wrapping_add(4), 0x370f7) {
                    w!(header.wrapping_add(4), pivot, 0x370fc);
                    w!(pivot.wrapping_add(8), parent, 0x37110);
                } else {
                    let grand = r!(parent.wrapping_add(4), 0x37101);
                    if parent == r!(grand.wrapping_add(8), 0x37104) {
                        w!(grand.wrapping_add(8), pivot, 0x37109);
                    } else {
                        w!(grand, pivot, 0x3710e);
                    }
                    w!(pivot.wrapping_add(8), parent, 0x37110);
                }
                w!(parent.wrapping_add(4), pivot, 0x37113);
                break;
            }
        }
        w!(x.wrapping_add(0x20), 1, 0x37116);
    }
    free(heap, removed, 0x3711e).map_err(|error| BuildingReleaseError::Call {
        site: 0x3711e,
        error,
    })?;
    let count = r!(tree.wrapping_add(0xc), 0x37123);
    let iterator = r!(iterator_slot, 0x37126);
    w!(tree.wrapping_add(0xc), count.wrapping_sub(1), 0x3712e);
    w!(out, iterator, 0x37138);
    Ok(out)
}

#[cfg(test)]
mod tests;
