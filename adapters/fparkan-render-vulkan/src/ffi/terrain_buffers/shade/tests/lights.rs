//! Test bindings for LightManager calls into the real CShade.

use super::{Dx7, Ngi};
use fparkan_terrain::{
    light::{
        lifecycle::{self, LifecycleHost},
        LightAllocator, LightError, LightHost,
    },
    shade_lights::{register_2a830, unregister_2aa60, ShadeLightHost},
};
use fparkan_x87::ngi32::driver::{delete_block, new_block, Heap};

struct Bound<'a, Q> {
    dx7: &'a mut Dx7,
    query: &'a mut Q,
}

impl<Q> LightAllocator for Bound<'_, Q> {
    fn light_new(&mut self, heap: &mut Heap, bytes: u32, rva: u32) -> u32 {
        new_block(heap, self.dx7, bytes, rva)
    }

    fn light_delete(&mut self, heap: &mut Heap, address: u32, rva: u32) {
        delete_block(heap, self.dx7, address, rva);
    }
}

impl<Q: FnMut(&mut Heap, u32, u32, &mut u32) -> Result<u32, LightError>> ShadeLightHost
    for Bound<'_, Q>
{
    fn query_parent(
        &mut self,
        heap: &mut Heap,
        parent: u32,
        iid: u32,
        out: &mut u32,
    ) -> Result<u32, LightError> {
        (self.query)(heap, parent, iid, out)
    }
}

impl<Q: FnMut(&mut Heap, u32, u32, &mut u32) -> Result<u32, LightError>> LightHost
    for Bound<'_, Q>
{
}

struct Calls<'a, C, G, Q> {
    ctx: &'a mut C,
    parts: fn(&mut C) -> (&mut Ngi, &mut Dx7),
    get_shade: &'a mut G,
    query: &'a mut Q,
}

fn shade_table(heap: &Heap, shade: u32, rva: u32, slot: u32) -> Result<(), LightError> {
    let mut bytes = [0; 4];
    for (i, byte) in bytes.iter_mut().enumerate() {
        let at = shade.wrapping_add(i as u32);
        if !heap.mapped(at) {
            return Err(LightError::Read { rva, address: at });
        }
        *byte = heap.byte(at, rva);
    }
    let table = u32::from_le_bytes(bytes);
    if table != 0x10065108 {
        return Err(LightError::MissingBinding {
            rva,
            receiver: table,
            slot,
        });
    }
    Ok(())
}

impl<C, G, Q> LifecycleHost for Calls<'_, C, G, Q>
where
    G: FnMut(&mut C) -> Result<u32, LightError>,
    Q: FnMut(&mut Heap, u32, u32, &mut u32) -> Result<u32, LightError>,
{
    fn heap(&mut self) -> &mut Heap {
        &mut (self.parts)(self.ctx).0.heap
    }

    fn get_shade(&mut self) -> Result<u32, LightError> {
        (self.get_shade)(self.ctx)
    }

    fn register(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        let (ngi, dx7) = (self.parts)(self.ctx);
        shade_table(&ngi.heap, shade, 0x4c065, 0x28)?;
        register_2a830(
            &mut Bound {
                dx7,
                query: self.query,
            },
            &mut ngi.heap,
            shade,
            owner,
        )
    }

    fn unregister(&mut self, shade: u32, owner: u32) -> Result<u32, LightError> {
        let (ngi, dx7) = (self.parts)(self.ctx);
        shade_table(&ngi.heap, shade, 0x4c000, 0x2c)?;
        unregister_2aa60(
            &mut Bound {
                dx7,
                query: self.query,
            },
            &mut ngi.heap,
            shade,
            owner,
        )
    }

    fn delete(&mut self, address: u32, rva: u32) -> Result<(), LightError> {
        let (ngi, dx7) = (self.parts)(self.ctx);
        if !ngi.heap.blocks.contains_key(&address) {
            return Err(LightError::Delete { rva, address });
        }
        delete_block(&mut ngi.heap, dx7, address, rva);
        Ok(())
    }
}

#[test]
fn actual_shade_and_manager_share_their_registration_and_teardown() {
    use super::{
        construct_shade_278e0, destroy_shade_28370, get_shade_27720, parts, prepare_shade_fixture,
        release_shade_28860, start, BACKGROUND,
    };
    use fparkan_terrain::{
        light::{create_4bd40, LightGlobals},
        shade_lights::HEADERS,
    };

    let mut ctx = start();
    prepare_shade_fixture(&mut ctx.0, &mut ctx.1);
    ctx.0.terrain_get_world_166a0(&mut ctx.1);
    let before = ctx.0.heap.blocks.clone();
    let mut query = |_: &mut Heap, _: u32, _: u32, _: &mut u32| -> Result<u32, LightError> {
        unreachable!("null parent")
    };
    let owner = {
        let (ngi, dx7) = parts(&mut ctx);
        create_4bd40(
            &mut Bound {
                dx7,
                query: &mut query,
            },
            &mut ngi.heap,
            &mut LightGlobals::default(),
            0,
            0,
            0,
            None,
        )
        .unwrap()
    };
    let rows = ctx.0.heap.word(owner + 0xc, 0);
    let mut get_shade = |ctx: &mut (Ngi, Dx7)| {
        Ok(get_shade_27720(ctx, parts, |ctx, this, outer| {
            construct_shade_278e0(
                ctx,
                parts,
                this,
                outer,
                Some(BACKGROUND),
                || {},
                |_, _| Ok(()),
                |_| Ok(()),
            )
        })
        .unwrap())
    };
    {
        let mut calls = Calls {
            ctx: &mut ctx,
            parts,
            get_shade: &mut get_shade,
            query: &mut query,
        };
        assert_eq!(
            lifecycle::event_4c050(&mut calls, owner, 0, 0, 0x1234),
            Ok(0x1234)
        );
        assert_eq!(lifecycle::event_4c050(&mut calls, owner, 4, 1, 0), Ok(1));
        assert_eq!(lifecycle::event_4c050(&mut calls, owner, 4, 0, 0), Ok(1));
    }
    let shade = ctx.0.terrain_buffers.shade_71f78;
    assert_ne!(shade, 0);
    for (group, expected) in [owner, 0, 0].into_iter().enumerate() {
        let header = shade + HEADERS[group];
        let data = ctx.0.heap.word(header, 0);
        assert_eq!(ctx.0.heap.word(header + 4, 0), 1);
        assert_eq!(ctx.0.heap.word(data, 0), expected);
    }
    {
        let mut calls = Calls {
            ctx: &mut ctx,
            parts,
            get_shade: &mut get_shade,
            query: &mut query,
        };
        assert_eq!(lifecycle::release_4c030(&mut calls, owner), Ok(0));
    }
    assert!(!ctx.0.heap.mapped(owner));
    assert!(!ctx.0.heap.mapped(rows));
    for header in HEADERS {
        assert_eq!(ctx.0.heap.word(shade + header + 4, 0), 0);
    }
    release_shade_28860(&mut ctx, parts, shade, |ctx, this| {
        destroy_shade_28370(ctx, parts, this, |_| Ok(()))
    })
    .unwrap();
    assert_eq!(ctx.0.heap.blocks, before);
}
