//! Optional GPU presentation effect. Never feed the unordered contact solve back into ticks.
const DIRECT: &str = "
fn pose(p:vec3f,kind:f32)->vec3f{return p;}
fn arrive(s:Parcel)->f32{return s.rest.w;}
fn span_for(s:Parcel,i:u32)->f32{return 0.75;}
fn route_for(s:Parcel,i:u32,f:f32,end:vec3f)->vec3f{return end;}
fn radius_for(s:Site)->f32{return u.style.x;}
";

/// Assemble a trusted application field or the straight-line, stationary target field.
/// Custom WGSL supplies all five DIRECT functions. No user asset code is executed.
pub fn solver(field: Option<&str>) -> String {
    [include_str!("grain_solver.wgsl"), field.unwrap_or(DIRECT)].join("\n")
}

/// Solver with loose and bound Gaussian splats, self-shadow and opaque composite.
pub fn shader(field: Option<&str>) -> String {
    solver(field) + "\n" + include_str!("grain_splat.wgsl")
}
use anyhow::{Result, ensure};
use wgpu::{BufferUsages as BU, util::DeviceExt};

pub type Lane = [f32; 4];
/// All lengths are local. Angles are radians, times are seconds.
pub struct Frame {
    pub eye_time: Lane,
    pub aim_fov: Lane,
    pub controls: [Lane; 5],
    /// Downward acceleration, minimum center height, contact and floor friction.
    pub physics: Lane,
    /// Display RGB and floor shadow strength.
    pub tint: Lane,
    /// Site radius, background desaturation, vignette, dither.
    pub style: Lane,
}

pub struct Pass {
    kernels: Vec<(wgpu::ComputePipeline, wgpu::BindGroup, u32)>,
    gr: wgpu::Buffer,
    stats: wgpu::Buffer,
    inputs: wgpu::Buffer,
    cells: wgpu::Buffer,
    pixels: wgpu::Buffer,
    shadow: wgpu::Buffer,
    dims: Lane,
}
impl Pass {
    /// Trusted shader field and matching single-sample input / rgba8unorm storage output.
    pub fn new(
        dev: &wgpu::Device,
        [w, h]: [u32; 2],
        bg: &wgpu::TextureView,
        out: &wgpu::TextureView,
        initial: &[[Lane; 3]],
        sites: &[[Lane; 2]],
        field: Option<&str>,
    ) -> Result<Self> {
        let limits = dev.limits();
        let max = limits.max_compute_workgroups_per_dimension as u64 * 128;
        let count = u64::from(w) * u64::from(h);
        for (len, stride) in [
            (initial.len() as u64, 48),
            (sites.len() as u64, 32),
            (count, 4),
        ] {
            ensure!(
                len > 0
                    && len <= max
                    && len <= 1 << 24
                    && len * stride <= limits.max_storage_buffer_binding_size,
                "unsupported granular buffer size"
            );
        }
        ensure!(
            limits.max_storage_buffers_per_shader_stage >= 5
                && limits.max_storage_buffer_binding_size >= 4194304,
            "insufficient storage limits"
        );
        let n = initial.len() as u32;
        let m = sites.len() as u32;
        ensure!(
            initial.iter().flatten().flatten().all(|x| x.is_finite())
                && initial.iter().all(|p| (0.0..=1.).contains(&p[1][3])),
            "invalid parcel"
        );
        ensure!(
            sites.iter().all(|s| s[0][3].to_bits() < n
                && s.iter().flatten().all(|x| x.is_finite())
                && s[1][..3].iter().any(|x| *x != 0.)),
            "invalid surface binding"
        );
        let buffer = |size: u64, usage| {
            dev.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        let storage = |bytes: &[u8]| {
            dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage: BU::STORAGE | BU::COPY_DST | BU::COPY_SRC,
            })
        };
        let inputs = buffer(256, BU::UNIFORM | BU::COPY_DST);
        let gr = storage(bytemuck::cast_slice(initial));
        let temp = buffer(48 * n as u64, BU::STORAGE);
        let points = storage(bytemuck::cast_slice(sites));
        let zero = BU::STORAGE | BU::COPY_DST;
        let cells = buffer(4 * 1048576, zero);
        let next = buffer(4 * n as u64, zero);
        let pixels = buffer(4 * w as u64 * h as u64, zero);
        let shadow = buffer(8 * 512 * 512, zero);
        let stats = buffer(16, zero | BU::COPY_SRC);
        let module = dev.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(shader(field).into()),
        });
        let mut kernels = vec![];
        let buffers = [
            &inputs, &gr, &temp, &cells, &next, &points, &pixels, &shadow, &stats,
        ];
        for (name, ids, num) in [
            ("predict", &[0, 1, 2, 3, 4][..], n),
            ("solve", &[0, 1, 2, 3, 4, 8], n),
            ("shadow_map", &[0, 1, 7], n),
            ("loose", &[0, 1, 6, 7], n),
            ("surface", &[0, 1, 5, 6, 7], m),
            ("finish", &[0, 6, 7, 9, 10], w * h),
        ] {
            let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: None,
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            });
            let entries: Vec<_> = ids
                .iter()
                .map(|&i| wgpu::BindGroupEntry {
                    binding: i,
                    resource: match i {
                        9 => wgpu::BindingResource::TextureView(bg),
                        10 => wgpu::BindingResource::TextureView(out),
                        _ => buffers[i as usize].as_entire_binding(),
                    },
                })
                .collect();
            let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(name),
                layout: &pipe.get_bind_group_layout(0),
                entries: &entries,
            });
            kernels.push((pipe, bind, num.div_ceil(128)));
        }
        Ok(Self {
            kernels,
            gr,
            stats,
            inputs,
            cells,
            pixels,
            shadow,
            dims: [w as f32, h as f32, n as f32, m as f32],
        })
    }
    pub fn state(&self) -> &wgpu::Buffer {
        &self.gr
    }
    pub fn stats(&self) -> &wgpu::Buffer {
        &self.stats
    }
    /// Submit once per encode (shared uniforms). Zero steps renders another view.
    pub fn encode(
        &mut self,
        queue: &wgpu::Queue,
        enc: &mut wgpu::CommandEncoder,
        f: &Frame,
        steps: u32,
        draw: bool,
    ) -> Result<()> {
        let mut data = [
            f.eye_time, f.aim_fov, self.dims, [0.; 4], [0.; 4], [0.; 4], [0.; 4], [0.; 4],
            f.physics, f.tint, f.style,
        ];
        data[3..8].copy_from_slice(&f.controls);
        ensure!(
            data.iter().flatten().all(|x| x.is_finite())
                && f.aim_fov[3] > 0.
                && f.aim_fov[3] < std::f32::consts::PI
                && (f.eye_time[0] != f.aim_fov[0] || f.eye_time[2] != f.aim_fov[2]),
            "invalid frame or vertical camera"
        );
        queue.write_buffer(&self.inputs, 0, bytemuck::cast_slice(&data));
        let dispatch = |enc: &mut wgpu::CommandEncoder, k: usize| {
            let mut pass = enc.begin_compute_pass(&Default::default());
            let (pipe, bind, num) = &self.kernels[k];
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, bind, &[]);
            pass.dispatch_workgroups(*num, 1, 1);
        };
        for _ in 0..steps {
            enc.clear_buffer(&self.cells, 0, None);
            dispatch(enc, 0);
            dispatch(enc, 1);
        }
        if draw {
            enc.clear_buffer(&self.pixels, 0, None);
            enc.clear_buffer(&self.shadow, 0, None);
            for k in 2..6 {
                dispatch(enc, k);
            }
        }
        Ok(())
    }
}

/// Portable little-endian initial state. GPU buffers and shader source stay local.
pub struct Cloud {
    /// [rest.xyz, arrival], [position.xyz, variation], [velocity.xyz, release].
    pub parcels: Vec<[Lane; 3]>,
    /// [point.xyz, parcel index as bits], [normal.xyz, variation].
    pub sites: Vec<[Lane; 2]>,
}
impl Cloud {
    pub fn pack(&self) -> Result<Vec<u8>> {
        let n = u32::try_from(self.parcels.len())?;
        let m = u32::try_from(self.sites.len())?;
        ensure!(
            n > 0 && m > 0 && n <= 1 << 24 && m <= 1 << 24,
            "invalid counts"
        );
        let mut out = b"LGRN0001".to_vec();
        out.extend(n.to_le_bytes());
        out.extend(m.to_le_bytes());
        for v in self
            .parcels
            .iter()
            .flatten()
            .chain(self.sites.iter().flatten())
            .flatten()
        {
            out.extend(v.to_le_bytes());
        }
        Ok(out)
    }
    pub fn unpack(bytes: &[u8]) -> Result<Self> {
        ensure!(
            bytes.len() >= 16 && bytes.starts_with(b"LGRN0001"),
            "bad grain header"
        );
        let n = u32::from_le_bytes(bytes[8..12].try_into()?) as usize;
        let m = u32::from_le_bytes(bytes[12..16].try_into()?) as usize;
        ensure!(
            n > 0 && m > 0 && n <= 1 << 24 && m <= 1 << 24 && bytes.len() == 16 + 48 * n + 32 * m,
            "invalid grain payload length"
        );
        let mut words = bytes[16..].chunks_exact(4);
        let mut lane = || {
            std::array::from_fn(|_| f32::from_le_bytes(words.next().unwrap().try_into().unwrap()))
        };
        let parcels = (0..n).map(|_| [lane(), lane(), lane()]).collect();
        let sites = (0..m).map(|_| [lane(), lane()]).collect();
        Ok(Self { parcels, sites })
    }
}
