use crate::core::picture::Screen;
use crate::core::types::{CpuInfo, DisplayInfo, GpuInfo, HardwareInfo, MemoryInfo};
use sysinfo::System;
#[cfg(windows)]
use windows::core::PCWSTR;
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
#[cfg(windows)]
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, D3D11_FEATURE_D3D11_OPTIONS2, D3D11_FEATURE_DATA_D3D11_OPTIONS2, D3D11_SDK_VERSION,
};
#[cfg(windows)]
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIAdapter1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
#[cfg(windows)]
use windows::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
};
#[cfg(target_os = "linux")]
use linux::{detect_display, detect_gpu_found as detect_gpu_linux, monitor_rate};
#[cfg(target_os = "linux")]
pub use linux::{power, shares_memory};
#[cfg(target_os = "linux")]
#[path = "hardware_linux.rs"]
mod linux;

#[cfg(target_os = "linux")]
pub fn detect_gpu() -> Option<GpuInfo> {
    detect_gpu_linux()
}

pub fn detect() -> HardwareInfo {
    let (cpu, memory) = detect_cpu_and_memory();
    HardwareInfo {
        cpu,
        memory,
        gpu: detect_gpu(),
        display: detect_display(None),
    }
}

/// The screen Omoio's window is on, which a game opens on too, and the
/// graphics card's memory. The main screen when the window's isn't known.
/// `None` when Windows names no screen or no graphics card.
pub fn screen(app: &tauri::AppHandle) -> Option<Screen> {
    use tauri::Manager;
    let graphics_memory = detect_gpu()?.dedicated_memory_bytes;
    let on = app.get_webview_window("main").and_then(|window| window.current_monitor().ok().flatten());
    let (width, height) = match on {
        Some(monitor) => (monitor.size().width, monitor.size().height),
        None => detect_display(None).map(|display| (display.width, display.height))?,
    };
    Some(Screen { width, height, graphics_memory })
}

/// How many pictures a second the screen Omoio's window is on shows, as it is
/// set in Windows. `None` when Windows doesn't say.
pub fn refresh_rate(app: &tauri::AppHandle) -> Option<u32> {
    use tauri::Manager;
    let on = app.get_webview_window("main").and_then(|window| window.current_monitor().ok().flatten());
    #[cfg(windows)]
    {
        // Its name is the device Windows knows it by, "\\\\.\\DISPLAY1".
        let device = on.and_then(|monitor| monitor.name().cloned());
        whole_rate(detect_display(device.as_deref())?.refresh_hz)
    }
    // GTK names a screen by its model, so it is found by where it is.
    #[cfg(target_os = "linux")]
    whole_rate(monitor_rate(on.map(|monitor| (monitor.position().x, monitor.position().y)))?)
}

/// Windows leaves out what is after the point, so a screen at 59.94 is at 59.
/// 0 and 1 stand for "the hardware's default" (DEVMODEW, Microsoft Learn).
fn whole_rate(hz: u32) -> Option<u32> {
    match hz {
        0 | 1 => None,
        59 | 119 | 143 | 164 | 239 => Some(hz + 1),
        _ => Some(hz),
    }
}

/// What Windows says of the power it runs on. `false` for both where it
/// doesn't know.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Power {
    pub on_battery: bool,
    pub saving: bool,
}

#[cfg(windows)]
pub fn power() -> Power {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    match unsafe { GetSystemPowerStatus(&mut status) } {
        Ok(()) => power_of(status.ACLineStatus, status.SystemStatusFlag),
        Err(_) => Power::default(),
    }
}

#[cfg(windows)]
/// `ACLineStatus` is 0 on battery, 1 plugged in and 255 when unknown.
/// `SystemStatusFlag` is 1 while Windows saves power (SYSTEM_POWER_STATUS,
/// Microsoft Learn).
fn power_of(line: u8, saver: u8) -> Power {
    Power { on_battery: line == 0, saving: saver == 1 }
}

fn detect_cpu_and_memory() -> (CpuInfo, MemoryInfo) {
    let mut sys = System::new_all();
    sys.refresh_cpu_all();
    sys.refresh_memory();

    let brand = sys
        .cpus()
        .first()
        .map(|cpu| cpu.brand().trim().to_string())
        .unwrap_or_else(|| "Unknown CPU".to_string());

    let cpu = CpuInfo {
        brand,
        physical_cores: System::physical_core_count(),
        logical_cores: sys.cpus().len(),
    };
    let memory = MemoryInfo {
        total_bytes: sys.total_memory(),
    };
    (cpu, memory)
}

#[cfg(windows)]
// DXGI reports dedicated video memory as a 64-bit SIZE_T. The alternative,
// WMI's Win32_VideoController.AdapterRAM, is a 32-bit field that silently
// wraps on any card with more than 4 GB of VRAM - which is most of them.
pub fn detect_gpu() -> Option<GpuInfo> {
    best_adapter().map(|(_, gpu)| gpu)
}

#[cfg(windows)]
/// Whether the graphics card has no memory of its own and shares the
/// processor's, which its size alone doesn't say: such a card can be given
/// gigabytes. Asked of Direct3D once, since that starts the card's driver.
/// `None` when Windows doesn't say.
pub fn shares_memory() -> Option<bool> {
    static SHARES: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    *SHARES.get_or_init(|| {
        let (adapter, _) = best_adapter()?;
        let mut device = None;
        let mut told = D3D11_FEATURE_DATA_D3D11_OPTIONS2::default();
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                Default::default(),
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )
            .ok()?;
            device?
                .CheckFeatureSupport(
                    D3D11_FEATURE_D3D11_OPTIONS2,
                    std::ptr::from_mut(&mut told).cast(),
                    size_of::<D3D11_FEATURE_DATA_D3D11_OPTIONS2>() as u32,
                )
                .ok()?;
        }
        Some(told.UnifiedMemoryArchitecture.as_bool())
    })
}

#[cfg(windows)]
fn best_adapter() -> Option<(IDXGIAdapter1, GpuInfo)> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<(IDXGIAdapter1, GpuInfo)> = None;

        for index in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(index) else {
                break;
            };
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue;
            }

            let name = String::from_utf16_lossy(&desc.Description)
                .trim_end_matches('\0')
                .to_string();
            let dedicated_memory_bytes = desc.DedicatedVideoMemory as u64;

            let is_better = best
                .as_ref()
                .is_none_or(|(_, b)| dedicated_memory_bytes > b.dedicated_memory_bytes);
            if is_better {
                let vendor_id = desc.VendorId;
                best = Some((adapter, GpuInfo { name, vendor_id, dedicated_memory_bytes }));
            }
        }

        best
    }
}

#[cfg(windows)]
/// The main screen without a device.
fn detect_display(device: Option<&str>) -> Option<DisplayInfo> {
    let device = device.map(windows::core::HSTRING::from);
    let device = device.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let found = unsafe { EnumDisplaySettingsW(device, ENUM_CURRENT_SETTINGS, &mut mode) };
    if found.as_bool() {
        Some(DisplayInfo {
            width: mode.dmPelsWidth,
            height: mode.dmPelsHeight,
            refresh_hz: mode.dmDisplayFrequency,
        })
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_screen_just_under_a_whole_rate_is_at_it() {
        assert_eq!([59, 60, 100, 119, 143, 240].map(whole_rate), [60, 60, 100, 120, 144, 240].map(Some));
        assert_eq!([0, 1].map(whole_rate), [None, None]);
    }

    #[cfg(windows)]
    #[test]
    fn only_a_pc_known_to_be_on_battery_is_said_to_be() {
        assert_eq!(power_of(0, 0), Power { on_battery: true, saving: false });
        assert_eq!(power_of(0, 1), Power { on_battery: true, saving: true });
        assert_eq!(power_of(1, 0), Power::default());
        assert_eq!(power_of(255, 0), Power::default(), "Windows doesn't know");
    }
}
