//! The graphics cards of this computer, as Vulkan lists them: in the
//! order Godot counts them in (`--gpu-index`), which Godot does not tell
//! (`rustine_game::gpu`). The one place, besides the extension's entry,
//! where `unsafe` is said: Vulkan's functions are foreign ones, called
//! here as their specification says, on an instance of our own that
//! goes before this returns.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char};

use ash::vk;
use rustine_game::gpu::{Gpu, GpuId, Kind};

/// The extensions of surfaces Godot's own instance has: Mesa's layer
/// that puts the card showing the desktop first orders the list by them,
/// so this one has them too where the loader does.
#[cfg(windows)]
const SURFACES: [&CStr; 2] = [ash::khr::surface::NAME, ash::khr::win32_surface::NAME];
#[cfg(not(windows))]
const SURFACES: [&CStr; 2] = [ash::khr::surface::NAME, ash::khr::xlib_surface::NAME];

/// The cards, or why Vulkan did not say.
pub fn list() -> Result<Vec<Gpu>, String> {
    // SAFETY: the system's Vulkan loader, loaded as Godot loads it; the
    // entry is kept until the instance made from it is gone.
    let entry = unsafe { ash::Entry::load() }.map_err(|why| why.to_string())?;
    // SAFETY: no layer named, a valid entry.
    let available = unsafe { entry.enumerate_instance_extension_properties(None) }
        .map_err(|why| why.to_string())?;
    let names: Vec<*const c_char> = SURFACES
        .iter()
        .filter(|name| {
            available
                .iter()
                .any(|there| there.extension_name_as_c_str() == Ok(**name))
        })
        .map(|name| name.as_ptr())
        .collect();
    let app = vk::ApplicationInfo::default()
        .application_name(c"Rustine")
        .api_version(vk::API_VERSION_1_0);
    let info = vk::InstanceCreateInfo::default()
        .application_info(&app)
        .enabled_extension_names(&names);
    // SAFETY: what it is made with outlives the call (`app`, `names`, whose
    // strings are static), and nothing is allocated by us.
    let instance = unsafe { entry.create_instance(&info, None) }.map_err(|why| why.to_string())?;
    // SAFETY: a valid instance; its physical devices live as long as it.
    let listed = unsafe { instance.enumerate_physical_devices() }.map(|devices| {
        devices
            .into_iter()
            .map(|device| {
                // SAFETY: a physical device of this instance, still there.
                let said = unsafe { instance.get_physical_device_properties(device) };
                Gpu {
                    id: GpuId {
                        vendor: said.vendor_id,
                        device: said.device_id,
                    },
                    name: said
                        .device_name_as_c_str()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    kind: match said.device_type {
                        vk::PhysicalDeviceType::DISCRETE_GPU => Kind::Discrete,
                        vk::PhysicalDeviceType::INTEGRATED_GPU => Kind::Integrated,
                        vk::PhysicalDeviceType::VIRTUAL_GPU => Kind::Virtual,
                        vk::PhysicalDeviceType::CPU => Kind::Cpu,
                        _ => Kind::Other,
                    },
                }
            })
            .collect()
    });
    // SAFETY: made above, nothing made from it is left, and it goes once.
    unsafe { instance.destroy_instance(None) };
    listed.map_err(|why| why.to_string())
}
