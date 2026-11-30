//! OpenXR for Sunrise. One session, two eye views, one look packet a tick.
mod session;

use mod_api::{Camera, ClientHost, ClientTickPreEvent, Hooks};

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        if let Some((yaw, pitch)) = session::look() {
            let _ = host.set_local_rotation(yaw, pitch);
        }
        if let Some(camera) = host.camera() {
            session::set_eye(eye_of(&camera), camera.far);
        }
    }
}

fn eye_of(camera: &Camera) -> [f64; 3] {
    [
        camera.position[0],
        camera.position[1] + f64::from(camera.eye_height),
        camera.position[2],
    ]
}

pub use session::{end_frame, eyes, look, on_vulkan, set_eye, Eye};
