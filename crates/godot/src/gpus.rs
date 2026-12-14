//! The graphics cards of this computer, in the order Godot counts them
//! in (`--gpu-index`), which Godot does not tell (`rustine_game::gpu`):
//! as Vulkan lists them where Godot draws with Vulkan, and where it draws
//! with Direct3D 12 as Windows does (DXGI), the most powerful first. The
//! one place, besides the extension's entry, where `unsafe` is said: both
//! lists come from foreign functions, called here as their makers say,
//! on an instance or a factory of our own that goes before this returns.
#![allow(unsafe_code)]

use std::ffi::{CStr, c_char};

use ash::vk;
use rustine_game::gpu::{Driver, Gpu, GpuId, Kind};

/// The extensions of surfaces Godot's own instance has: Mesa's layer
/// that puts the card showing the desktop first orders the list by them,
/// so this one has them too where the loader does.
#[cfg(windows)]
const SURFACES: [&CStr; 2] = [ash::khr::surface::NAME, ash::khr::win32_surface::NAME];
#[cfg(target_os = "android")]
const SURFACES: [&CStr; 2] = [ash::khr::surface::NAME, ash::khr::android_surface::NAME];
#[cfg(not(any(windows, target_os = "android")))]
const SURFACES: [&CStr; 2] = [ash::khr::surface::NAME, ash::khr::xlib_surface::NAME];

/// The cards as `driver` counts them, or why it did not say.
pub fn list(driver: Driver) -> Result<Vec<Gpu>, String> {
    match driver {
        Driver::Vulkan => vulkan(),
        Driver::Direct3d12 => dxgi(),
    }
}

/// Direct3D 12 is Windows' own.
#[cfg(not(windows))]
fn dxgi() -> Result<Vec<Gpu>, String> {
    Err("no Direct3D 12 on this system".to_string())
}

/// The cards as Windows lists them for Direct3D 12, in the order Godot
/// asks for them in (`RenderingContextDriverD3D12`): by performance where
/// Windows knows how (since 2018), else as they come; the one Windows
/// draws with by itself, on the processor, among them.
#[cfg(windows)]
fn dxgi() -> Result<Vec<Gpu>, String> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE,
        IDXGIAdapter1, IDXGIFactory1, IDXGIFactory6,
    };
    use windows::core::Interface;

    // SAFETY: no argument but the interface asked for; the factory is
    // ours and goes when this returns.
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1() }.map_err(|why| why.to_string())?;
    let by_performance = factory.cast::<IDXGIFactory6>().ok();
    let mut cards = Vec::new();
    for place in 0.. {
        // SAFETY: a factory that lives; a place beyond the last card is
        // an error it answers, which ends the list.
        let card: windows::core::Result<IDXGIAdapter1> = match &by_performance {
            Some(factory) => unsafe {
                factory.EnumAdapterByGpuPreference(place, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)
            },
            None => unsafe { factory.EnumAdapters1(place) },
        };
        let Ok(card) = card else {
            break;
        };
        // SAFETY: a card this factory just gave, still there.
        let said = unsafe { card.GetDesc1() };
        cards.push(match said {
            Ok(said) => {
                let name = &said.Description;
                let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
                Gpu {
                    id: GpuId {
                        vendor: said.VendorId,
                        device: said.DeviceId,
                    },
                    name: String::from_utf16_lossy(&name[..end]),
                    // As Godot tells them apart there.
                    kind: if said.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                        Kind::Cpu
                    } else if said.DedicatedVideoMemory > 0 {
                        Kind::Discrete
                    } else {
                        Kind::Integrated
                    },
                }
            }
            // It keeps its place all the same: the places are Godot's.
            Err(_) => Gpu {
                id: GpuId {
                    vendor: 0,
                    device: 0,
                },
                name: String::new(),
                kind: Kind::Other,
            },
        });
    }
    Ok(cards)
}

/// The cards as Vulkan lists them.
fn vulkan() -> Result<Vec<Gpu>, String> {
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
