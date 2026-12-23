use super::*;
use crate::ffi::terrain_buffers::shade::get_shade_27720;
use fparkan_terrain::camera_layer::layer_params_28250;
use fparkan_x87::iron3d::instrument::{pose_412a0, InstrumentPose, PoseInput, PoseSource};

impl Ngi {
    // iron3d.dll RVA 0x412a0, pose from the live FastProc dispatch and CShade.
    pub(in crate::ffi) fn instrument_pose(
        &mut self,
        dx7: &mut Dx7,
        input: PoseInput,
        stack: &mut X87Stack,
        errno: &mut u32,
        side: &str,
        kind: Option<u32>,
        logged: &mut bool,
    ) -> Result<Option<InstrumentPose>, String> {
        let mut mxcsr = self.mxcsr;
        let mut length = self.length_3722c;
        let dispatch = self.data.dispatch;
        let before = mxcsr;
        let mut planes = Ok([0; 2]);
        let result = pose_412a0(
            stack,
            errno,
            &mut mxcsr,
            &mut length,
            &dispatch,
            input,
            || {
                planes = self.instrument_planes_41c42(dx7, side);
                planes.as_ref().ok().copied()
            },
        );
        self.mxcsr = mxcsr;
        self.length_3722c = length;
        let planes = planes?;
        let pose = result?;
        if let Some(pose) = pose.as_ref().filter(|_| !*logged) {
            let (same, source) = match input.source {
                PoseSource::Same(m) => (1, [m[1], m[5], m[9]]),
                PoseSource::Other { origin, .. } => (0, origin),
            };
            let kind = kind.map_or_else(|| "none".to_string(), |value| format!("{value:08x}"));
            eprintln!("ngi32_coverage instrument_pose side={side} same={same} kind={kind} inverse={:08x} radius={:08x} planes={planes:08x?} center={:08x?} source={source:08x?} forward={:08x?} distance={:08x} fov={:08x} raw={:08x?} status={:08x} before={before:08x} mxcsr={:08x} cell={:08x} errno={:08x}",
                input.inverse, input.radius, input.center, pose.forward, pose.distance, pose.fov,
                pose.matrix, stack.status, self.mxcsr, self.length_3722c, *errno);
            *logged = true;
        }
        Ok(pose)
    }

    // iron3d.dll RVA 0x41c42..0x41c52, GetShade through the cd064 thunk.
    fn instrument_planes_41c42(&mut self, dx7: &mut Dx7, side: &str) -> Result<[u32; 2], String> {
        if self.terrain_buffers.shade_flag_72048 == 0 {
            return Err("iron3d.dll RVA 0x41c42: CShade is not loaded".into());
        }
        let shade = get_shade_27720(
            &mut (&mut *self, &mut *dx7),
            |(ngi, dx7)| (&mut **ngi, &mut **dx7),
            |_, _, _| Err("iron3d.dll RVA 0x41c42: CShade constructor requires World3D".into()),
        )?;
        if shade == 0 {
            return Err("iron3d.dll RVA 0x41c42: missing CShade".into());
        }
        if self.heap.word(shade, 0x41c47) != 0x10065108 {
            return Err("iron3d.dll RVA 0x41c47: invalid CShade vtable".into());
        }
        let params = layer_params_28250(&self.heap, shade, 0, 0);
        let near = self.heap.word(params.wrapping_add(4), 0x41c4f);
        let far = self.heap.word(params.wrapping_add(8), 0x41c52);
        if std::env::var_os("FPARKAN_TRACE_TERRAIN_QUEUE").as_deref()
            == Some(std::ffi::OsStr::new("1"))
        {
            let so = self.heap.word(shade.wrapping_add(0xc), 0x41c4c);
            let sp = self.heap.word(shade.wrapping_add(0x10), 0x41c4c);
            let sc = self.heap.word(shade.wrapping_add(0xbb8), 0x41c4c);
            let sr = self.heap.word(shade.wrapping_add(0xbcc), 0x41c4c);
            eprintln!("ngi32_coverage terrain_params side={side} shade={shade:08x} so={so:08x} sp={sp:08x} sc={sc:08x} sr={sr:08x} params={params:08x} near={near:08x} far={far:08x}");
        }
        Ok([near, far])
    }
}
