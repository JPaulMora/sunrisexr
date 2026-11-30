fn vulkan_device(device: &mut VulkanDevice) {
    mod_sunrisexr::on_vulkan(
        &mut device.instance_extensions,
        device.instance,
        &mut device.physical_device,
        &mut device.device_extensions,
        device.device,
        device.queue,
        device.queue_family,
        device.queue_index,
    );
}
