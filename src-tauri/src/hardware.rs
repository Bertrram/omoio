use crate::core::picture::Screen;
use crate::core::types::{CpuInfo, DisplayInfo, GpuInfo, HardwareInfo, MemoryInfo};
use sysinfo::System;
use windows::core::PCWSTR;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE};
use windows::Win32::Graphics::Gdi::{
    EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS,
};

pub fn detect() -> HardwareInfo {
    let (cpu, memory) = detect_cpu_and_memory();
    HardwareInfo {
        cpu,
        memory,
        gpu: detect_gpu(),
        display: detect_display(),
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
        None => detect_display().map(|display| (display.width, display.height))?,
    };
    Some(Screen { width, height, graphics_memory })
}

/// What Windows says of the power it runs on. `false` for both where it
/// doesn't know.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Power {
    pub on_battery: bool,
    pub saving: bool,
}

pub fn power() -> Power {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    match unsafe { GetSystemPowerStatus(&mut status) } {
        Ok(()) => power_of(status.ACLineStatus, status.SystemStatusFlag),
        Err(_) => Power::default(),
    }
}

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

// DXGI reports dedicated video memory as a 64-bit SIZE_T. The alternative,
// WMI's Win32_VideoController.AdapterRAM, is a 32-bit field that silently
// wraps on any card with more than 4 GB of VRAM - which is most of them.
pub fn detect_gpu() -> Option<GpuInfo> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut best: Option<GpuInfo> = None;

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
                .is_none_or(|b| dedicated_memory_bytes > b.dedicated_memory_bytes);
            if is_better {
                best = Some(GpuInfo {
                    name,
                    vendor_id: desc.VendorId,
                    dedicated_memory_bytes,
                });
            }
        }

        best
    }
}

fn detect_display() -> Option<DisplayInfo> {
    let mut mode = DEVMODEW {
        dmSize: std::mem::size_of::<DEVMODEW>() as u16,
        ..Default::default()
    };
    let found = unsafe { EnumDisplaySettingsW(PCWSTR::null(), ENUM_CURRENT_SETTINGS, &mut mode) };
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
    fn only_a_pc_known_to_be_on_battery_is_said_to_be() {
        assert_eq!(power_of(0, 0), Power { on_battery: true, saving: false });
        assert_eq!(power_of(0, 1), Power { on_battery: true, saving: true });
        assert_eq!(power_of(1, 0), Power::default());
        assert_eq!(power_of(255, 0), Power::default(), "Windows doesn't know");
    }
}
