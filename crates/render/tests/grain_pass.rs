use render::{
    gpu::Gpu,
    granular::{Frame, Pass},
};
#[test]
fn tilted_pair_moves_to_distinct_targets() -> anyhow::Result<()> {
    let gpu = Gpu::new_headless()?;
    let d = &gpu.device;
    let view = |usage| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 64,
                height: 64,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage,
            view_formats: &[],
        })
        .create_view(&Default::default())
    };
    let mut p = Pass::new(
        d,
        [64, 64],
        &view(wgpu::TextureUsages::TEXTURE_BINDING),
        &view(wgpu::TextureUsages::STORAGE_BINDING),
        &[
            [[0., 1., 0., 1.], [0., 0., 0., 0.], [0.; 4]],
            [[1., 2., 0., 1.], [0.1, 0., 0., 0.], [0.; 4]],
        ],
        &[[[0., 1., 0., 0.], [0., 0., 1., 0.]]],
        None,
    )?;
    let mut e = d.create_command_encoder(&Default::default());
    p.encode(
        &gpu.queue,
        &mut e,
        &Frame {
            eye_time: [0., 1., 5., 2.],
            aim_fov: [0., 1., 0., 0.8],
            controls: [[0.; 4]; 5],
            physics: [9.81, 0., 0., 0.],
            tint: [0., 1., 1., 0.],
            style: [0.02, 0., 0., 0.],
        },
        1,
        true,
    )?;
    let buf = d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: 96,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    e.copy_buffer_to_buffer(p.state(), 0, &buf, 0, 96);
    gpu.queue.submit([e.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    d.poll(wgpu::PollType::wait_indefinitely())?;
    let bytes = buf.slice(..).get_mapped_range()?;
    let lanes: &[f32] = bytemuck::cast_slice(&bytes);
    assert_eq!((lanes[5], lanes[17]), (1., 2.));
    Ok(())
}
