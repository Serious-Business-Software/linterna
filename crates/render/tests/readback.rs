use render::gpu::Gpu;
use render::readback::Readback;

/// Uploads a non-uniform image whose row (300 px, 1200 bytes) is not a multiple of 256 and checks every pixel read back.
#[test]
fn readback_removes_row_padding_and_writes_png() {
    let gpu = Gpu::new_headless().expect("gpu");
    assert!(!gpu.adapter_summary().is_empty());
    let size = [300u32, 5];
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let expected = |x: u32, y: u32| [(x % 256) as u8, (y * 40) as u8, (x / 256) as u8 * 100, 255];
    let data: Vec<u8> = (0..size[1])
        .flat_map(|y| (0..size[0]).flat_map(move |x| expected(x, y)))
        .collect();
    gpu.queue.write_texture(
        texture.as_image_copy(),
        &data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size[0] * 4),
            rows_per_image: Some(size[1]),
        },
        wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
    );
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    let readback = Readback::new(&gpu, size);
    readback.encode_copy(&mut encoder, &texture);
    gpu.queue.submit([encoder.finish()]);
    let image = readback.finish(&gpu).expect("readback");
    assert_eq!((image.width, image.height), (300, 5));
    assert_eq!(image.pixels.len(), 300 * 5 * 4);
    for y in 0..size[1] {
        for x in 0..size[0] {
            assert_eq!(image.pixel(x, y), expected(x, y), "pixel {x},{y}");
        }
    }

    let path =
        std::env::temp_dir().join(format!("render-readback-test-{}.png", std::process::id()));
    image.write_png(&path).expect("png");
    let decoder = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&path).unwrap()));
    let reader = decoder.read_info().unwrap();
    assert_eq!((reader.info().width, reader.info().height), (300, 5));
}
