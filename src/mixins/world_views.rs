fn world_views(views: &mut WorldViews<'_>) {
    let Some(device) = shared_device() else {
        return;
    };
    let preferred = match views.frame_format() {
        wgpu::TextureFormat::Rgba16Float => 97,
        wgpu::TextureFormat::Rgba16Unorm => 91,
        wgpu::TextureFormat::Bgra8Unorm => 44,
        wgpu::TextureFormat::Rgba8Unorm => 37,
        _ => 0,
    };
    let Some(pair) = mod_sunrisexr::eyes(preferred) else {
        return;
    };
    let mut id = 1u64;
    for eye in pair {
        let Some(format) = (match eye.vk_format {
            97 => Some(wgpu::TextureFormat::Rgba16Float),
            91 => Some(wgpu::TextureFormat::Rgba16Unorm),
            44 => Some(wgpu::TextureFormat::Bgra8Unorm),
            37 => Some(wgpu::TextureFormat::Rgba8Unorm),
            _ => None,
        }) else {
            continue;
        };
        let Some(texture) = import_color(&device, eye.image, [eye.width, eye.height], format) else {
            continue;
        };
        views.color(id, texture);
        let _ = views.push(
            WorldView::new(
                id,
                DVec3::new(eye.x, eye.y, eye.z),
                eye.yaw,
                eye.pitch,
                70.0,
                [eye.width, eye.height],
            )
            .with_roll(eye.roll)
            .with_projection(openxr_projection(eye.left, eye.right, eye.down, eye.up, eye.far)),
        );
        id += 1;
    }
}
