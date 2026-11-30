//! The OpenXR session: one instance, one reference space, one swapchain per eye.
//! The engine draws each eye. This module waits, locates, and ends the frame.

use std::cell::RefCell;
use std::sync::Mutex;

use glam::Quat;

static LOOK: Mutex<Option<(f32, f32)>> = Mutex::new(None);
static EYE: Mutex<Option<([f64; 3], f32)>> = Mutex::new(None);

/// Yaw and pitch, in degrees, from the last located head pose.
pub fn look() -> Option<(f32, f32)> {
    LOOK.lock().ok().and_then(|look| *look)
}

/// The player eye, in blocks, and the far plane, captured on the client tick.
pub fn set_eye(position: [f64; 3], far: f32) {
    if let Ok(mut eye) = EYE.lock() {
        *eye = Some((position, far));
    }
}

fn eye() -> Option<([f64; 3], f32)> {
    EYE.lock().ok().and_then(|eye| *eye)
}

/// OpenXR's orientation as Minecraft yaw, pitch and roll, in degrees.
/// Yaw 0 looks along +Z. Positive yaw turns toward -X. Negative pitch looks up.
pub fn headset_look(x: f32, y: f32, z: f32, w: f32) -> (f32, f32, f32) {
    let turned = Quat::from_rotation_y(std::f32::consts::PI) * Quat::from_xyzw(x, y, z, w);
    let forward = turned * glam::Vec3::NEG_Z;
    let yaw = (-forward.x).atan2(forward.z).to_degrees();
    let pitch = (-forward.y.clamp(-1.0, 1.0)).asin().to_degrees();
    let up = turned * glam::Vec3::Y;
    let flat = (up - forward * up.dot(forward)).normalize_or_zero();
    let world = (glam::Vec3::Y - forward * forward.y).normalize_or_zero();
    let roll = if flat.length_squared() < 1e-6 || world.length_squared() < 1e-6 {
        0.0
    } else {
        world
            .cross(flat)
            .dot(forward)
            .atan2(world.dot(flat))
            .to_degrees()
    };
    (yaw, pitch, roll)
}

/// An OpenXR position, in meters, in Minecraft's axes. One block is one meter.
pub fn map_offset(x: f32, y: f32, z: f32) -> [f64; 3] {
    [-f64::from(x), f64::from(y), -f64::from(z)]
}

/// One eye for this frame.
pub struct Eye {
    pub image: u64,
    pub width: u32,
    pub height: u32,
    pub vk_format: u32,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
    pub left: f32,
    pub right: f32,
    pub down: f32,
    pub up: f32,
    pub far: f32,
}

struct Swapchain {
    swapchain: openxr::Swapchain<openxr::Vulkan>,
    images: Vec<u64>,
    width: u32,
    height: u32,
    format: u32,
}

struct InFlight {
    index: usize,
    pose: openxr::Posef,
    fov: openxr::Fovf,
}

struct Instance {
    instance: openxr::Instance,
    system: openxr::SystemId,
}

struct OpenXr {
    instance: openxr::Instance,
    session: openxr::Session<openxr::Vulkan>,
    waiter: openxr::FrameWaiter,
    stream: openxr::FrameStream<openxr::Vulkan>,
    space: openxr::Space,
    system: openxr::SystemId,
    blend: openxr::EnvironmentBlendMode,
    swapchains: Vec<Swapchain>,
    running: bool,
    begun: bool,
    display_time: openxr::Time,
    inflight: Vec<InFlight>,
    events: openxr::EventDataBuffer,
}

enum Stage {
    Instance(Instance),
    Session(OpenXr),
}

thread_local! {
    static STAGE: RefCell<Option<Stage>> = RefCell::new(None);
}

/// The three asks before and during the Vulkan device open.
pub fn on_vulkan(
    instance_extensions: &mut Vec<String>,
    instance: u64,
    physical_device: &mut u64,
    device_extensions: &mut Vec<String>,
    device: u64,
    queue: u64,
    queue_family: u32,
    queue_index: u32,
) {
    let _ = queue;
    if device != 0 {
        if let Err(error) = start_session(instance, *physical_device, device, queue_family, queue_index)
        {
            log::warn!("sunrisexr: no OpenXR session: {error}");
        }
        return;
    }
    if instance != 0 {
        if let Some((physical, extensions)) = graphics_device(instance) {
            *physical_device = physical;
            *device_extensions = extensions;
        }
        return;
    }
    match instance_requirements() {
        Ok(names) => *instance_extensions = names,
        Err(error) => log::info!("sunrisexr: no OpenXR runtime ({error})"),
    }
}

fn entry() -> openxr::Result<openxr::Entry> {
    // Safety: the loader is loaded once and kept for the process.
    unsafe { openxr::Entry::load() }.map_err(|_| openxr::sys::Result::ERROR_RUNTIME_UNAVAILABLE)
}

fn identity_pose() -> openxr::Posef {
    openxr::Posef {
        orientation: openxr::Quaternionf {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            w: 1.0,
        },
        position: openxr::Vector3f {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        },
    }
}

fn instance_requirements() -> openxr::Result<Vec<String>> {
    let loaded = entry()?;
    let available = loaded.enumerate_extensions()?;
    if !available.khr_vulkan_enable {
        return Err(openxr::sys::Result::ERROR_EXTENSION_NOT_PRESENT.into());
    }
    let mut enabled = openxr::ExtensionSet::default();
    enabled.khr_vulkan_enable = true;
    let instance = loaded.create_instance(
        &openxr::ApplicationInfo {
            application_name: "SunriseXR",
            application_version: 1,
            engine_name: "Sunrise",
            engine_version: 1,
            // This session uses OpenXR 1.0. The crate's current version is 1.1, which SteamVR rejects.
            api_version: openxr::Version::new(1, 0, 0),
        },
        &enabled,
        &[],
    )?;
    let system = instance.system(openxr::FormFactor::HEAD_MOUNTED_DISPLAY)?;
    let names = instance.vulkan_legacy_instance_extensions(system)?;
    STAGE.with(|slot| {
        *slot.borrow_mut() = Some(Stage::Instance(Instance { instance, system }));
    });
    Ok(split_extensions(&names))
}

fn graphics_device(vk_instance: u64) -> Option<(u64, Vec<String>)> {
    STAGE.with(|slot| {
        let stage = slot.borrow();
        let Stage::Instance(open) = stage.as_ref()? else {
            return None;
        };
        let physical = unsafe {
            open.instance
                .vulkan_graphics_device(open.system, vk_instance as *const _)
        }
        .ok()?;
        let names = open
            .instance
            .vulkan_legacy_device_extensions(open.system)
            .ok()?;
        Some((physical as usize as u64, split_extensions(&names)))
    })
}

fn start_session(
    vk_instance: u64,
    physical_device: u64,
    device: u64,
    queue_family: u32,
    queue_index: u32,
) -> openxr::Result<()> {
    let open = match STAGE.with(|slot| slot.borrow_mut().take()) {
        Some(Stage::Instance(open)) => open,
        other => {
            STAGE.with(|slot| *slot.borrow_mut() = other);
            return Ok(());
        }
    };
    // The runtime rejects the session unless this was called first.
    if let Err(error) = open
        .instance
        .graphics_requirements::<openxr::Vulkan>(open.system)
    {
        STAGE.with(|slot| *slot.borrow_mut() = Some(Stage::Instance(open)));
        return Err(error);
    }
    let binding = openxr::vulkan::SessionCreateInfo {
        instance: vk_instance as *const _,
        physical_device: physical_device as *const _,
        device: device as *const _,
        queue_family_index: queue_family,
        queue_index,
    };
    // Safety: the handles are the Vulkan instance, physical device and device the renderer opened.
    let (session, waiter, stream) =
        match unsafe { open.instance.create_session(open.system, &binding) } {
            Ok(created) => created,
            Err(error) => {
                STAGE.with(|slot| *slot.borrow_mut() = Some(Stage::Instance(open)));
                return Err(error);
            }
        };
    let space = match session.create_reference_space(openxr::ReferenceSpaceType::LOCAL, identity_pose())
    {
        Ok(space) => space,
        Err(error) => {
            STAGE.with(|slot| *slot.borrow_mut() = Some(Stage::Instance(open)));
            return Err(error);
        }
    };
    let modes = open
        .instance
        .enumerate_environment_blend_modes(open.system, openxr::ViewConfigurationType::PRIMARY_STEREO)
        .unwrap_or_default();
    let blend = modes
        .iter()
        .copied()
        .find(|mode| *mode == openxr::EnvironmentBlendMode::OPAQUE)
        .or_else(|| modes.first().copied())
        .unwrap_or(openxr::EnvironmentBlendMode::OPAQUE);
    STAGE.with(|slot| {
        *slot.borrow_mut() = Some(Stage::Session(OpenXr {
            instance: open.instance,
            session,
            waiter,
            stream,
            space,
            system: open.system,
            blend,
            swapchains: Vec::new(),
            running: false,
            begun: false,
            display_time: openxr::Time::from_nanos(0),
            inflight: Vec::new(),
            events: openxr::EventDataBuffer::new(),
        }));
    });
    Ok(())
}

fn split_extensions(names: &str) -> Vec<String> {
    names.split_whitespace().map(str::to_owned).collect()
}

/// Locate the eyes and acquire their swapchain images. The frame stays open until [`end_frame`].
pub fn eyes(preferred_format: u32) -> Option<[Eye; 2]> {
    STAGE.with(|slot| {
        let mut stage = slot.borrow_mut();
        let Some(Stage::Session(open)) = stage.as_mut() else {
            return None;
        };
        match open.frame(preferred_format) {
            Ok(eyes) => eyes,
            Err(error) => {
                log::warn!("sunrisexr: OpenXR frame failed: {error}");
                None
            }
        }
    })
}

/// Releases the swapchain images and submits the projection layer.
pub fn end_frame() {
    STAGE.with(|slot| {
        if let Some(Stage::Session(open)) = slot.borrow_mut().as_mut() {
            open.end();
        }
    });
}

impl OpenXr {
    fn poll(&mut self) {
        loop {
            let event = match self.instance.poll_event(&mut self.events) {
                Ok(Some(event)) => event,
                _ => break,
            };
            let openxr::Event::SessionStateChanged(changed) = event else {
                continue;
            };
            match changed.state() {
                openxr::SessionState::READY => {
                    if self
                        .session
                        .begin(openxr::ViewConfigurationType::PRIMARY_STEREO)
                        .is_ok()
                    {
                        self.running = true;
                    }
                }
                openxr::SessionState::STOPPING => {
                    let _ = self.session.end();
                    self.running = false;
                }
                openxr::SessionState::EXITING | openxr::SessionState::LOSS_PENDING => {
                    self.running = false;
                }
                _ => {}
            }
        }
    }

    fn frame(&mut self, preferred_format: u32) -> openxr::Result<Option<[Eye; 2]>> {
        self.poll();
        if self.begun {
            self.end();
        }
        if !self.running {
            return Ok(None);
        }
        let state = self.waiter.wait()?;
        self.stream.begin()?;
        self.begun = true;
        self.display_time = state.predicted_display_time;
        if !state.should_render {
            return Ok(None);
        }
        self.ensure_swapchains(preferred_format)?;
        if self.swapchains.len() != 2 {
            return Ok(None);
        }
        let (flags, located) = self.session.locate_views(
            openxr::ViewConfigurationType::PRIMARY_STEREO,
            state.predicted_display_time,
            &self.space,
        )?;
        if !flags.contains(openxr::ViewStateFlags::POSITION_VALID | openxr::ViewStateFlags::ORIENTATION_VALID)
            || located.len() != 2
        {
            return Ok(None);
        }
        let Some((origin, far)) = eye() else {
            return Ok(None);
        };
        let mut drawn = Vec::with_capacity(2);
        for (index, view) in located.iter().enumerate() {
            let swapchain = &mut self.swapchains[index];
            let image_index = swapchain.swapchain.acquire_image()?;
            swapchain.swapchain.wait_image(openxr::Duration::INFINITE)?;
            let image = swapchain.images[image_index as usize];
            self.inflight.push(InFlight {
                index,
                pose: view.pose,
                fov: view.fov,
            });
            let (yaw, pitch, roll) = headset_look(
                view.pose.orientation.x,
                view.pose.orientation.y,
                view.pose.orientation.z,
                view.pose.orientation.w,
            );
            let [ox, oy, oz] = map_offset(
                view.pose.position.x,
                view.pose.position.y,
                view.pose.position.z,
            );
            drawn.push(Eye {
                image,
                width: swapchain.width,
                height: swapchain.height,
                vk_format: swapchain.format,
                x: origin[0] + ox,
                y: origin[1] + oy,
                z: origin[2] + oz,
                yaw,
                pitch,
                roll,
                left: view.fov.angle_left.tan(),
                right: view.fov.angle_right.tan(),
                down: view.fov.angle_down.tan(),
                up: view.fov.angle_up.tan(),
                far,
            });
        }
        if let Some(eye) = drawn.first()
            && let Ok(mut look) = LOOK.lock()
        {
            *look = Some((eye.yaw, eye.pitch));
        }
        Ok(drawn.try_into().ok())
    }

    fn ensure_swapchains(&mut self, preferred_format: u32) -> openxr::Result<()> {
        if !self.swapchains.is_empty() {
            return Ok(());
        }
        let views = self.instance.enumerate_view_configuration_views(
            self.system,
            openxr::ViewConfigurationType::PRIMARY_STEREO,
        )?;
        if views.len() < 2 {
            return Ok(());
        }
        for view in views.iter().take(2) {
            let width = view.recommended_image_rect_width;
            let height = view.recommended_image_rect_height;
            let format = choose_format(&self.session, preferred_format)?;
            let swapchain = self.session.create_swapchain(&openxr::SwapchainCreateInfo {
                create_flags: openxr::SwapchainCreateFlags::EMPTY,
                usage_flags: openxr::SwapchainUsageFlags::COLOR_ATTACHMENT
                    | openxr::SwapchainUsageFlags::SAMPLED
                    | openxr::SwapchainUsageFlags::TRANSFER_SRC
                    | openxr::SwapchainUsageFlags::TRANSFER_DST,
                format,
                sample_count: 1,
                width,
                height,
                face_count: 1,
                array_size: 1,
                mip_count: 1,
            })?;
            let images = swapchain.enumerate_images()?;
            self.swapchains.push(Swapchain {
                swapchain,
                images,
                width,
                height,
                format,
            });
        }
        Ok(())
    }

    fn end(&mut self) {
        if !self.begun {
            return;
        }
        let views: Vec<_> = self
            .inflight
            .iter()
            .map(|eye| {
                let swapchain = &self.swapchains[eye.index];
                openxr::CompositionLayerProjectionView::new()
                    .pose(eye.pose)
                    .fov(eye.fov)
                    .sub_image(
                        openxr::SwapchainSubImage::new()
                            .swapchain(&swapchain.swapchain)
                            .image_rect(openxr::Rect2Di {
                                offset: openxr::Offset2Di { x: 0, y: 0 },
                                extent: openxr::Extent2Di {
                                    width: swapchain.width as i32,
                                    height: swapchain.height as i32,
                                },
                            })
                            .image_array_index(0),
                    )
            })
            .collect();
        let submitted = if views.len() == 2 {
            let layer = openxr::CompositionLayerProjection::new()
                .space(&self.space)
                .views(&views);
            self.stream.end(self.display_time, self.blend, &[&layer])
        } else {
            self.stream.end(self.display_time, self.blend, &[])
        };
        if let Err(error) = submitted {
            log::warn!("sunrisexr: OpenXR frame was not submitted: {error}");
        }
        drop(views);
        let indices: Vec<usize> = self.inflight.iter().map(|eye| eye.index).collect();
        for index in indices {
            let _ = self.swapchains[index].swapchain.release_image();
        }
        self.inflight.clear();
        self.begun = false;
    }
}

fn choose_format(session: &openxr::Session<openxr::Vulkan>, preferred: u32) -> openxr::Result<u32> {
    let formats = session.enumerate_swapchain_formats()?;
    for format in [preferred, 97, 91, 44, 37] {
        if format != 0 && formats.contains(&format) {
            return Ok(format);
        }
    }
    formats
        .first()
        .copied()
        .ok_or(openxr::sys::Result::ERROR_SWAPCHAIN_FORMAT_UNSUPPORTED)
}

#[cfg(test)]
mod tests {
    use super::{headset_look, map_offset};

    #[test]
    fn an_identity_headset_looks_south_and_level() {
        let (yaw, pitch, roll) = headset_look(0.0, 0.0, 0.0, 1.0);
        assert!(yaw.abs() < 1e-3, "{yaw}");
        assert!(pitch.abs() < 1e-3, "{pitch}");
        assert!(roll.abs() < 1e-3, "{roll}");
    }

    #[test]
    fn looking_up_is_a_negative_pitch() {
        let up = glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let (_yaw, pitch, _roll) = headset_look(up.x, up.y, up.z, up.w);
        assert!((pitch + 90.0).abs() < 0.5, "{pitch}");
    }

    #[test]
    fn an_eye_offset_follows_the_same_axes() {
        assert_eq!(map_offset(0.25, 0.0, -0.125), [-0.25, 0.0, 0.125]);
    }
}
