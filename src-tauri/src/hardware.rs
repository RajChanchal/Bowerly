//! Hardware detection for the setup wizard: RAM, CPU, GPU / Apple Silicon and
//! free disk space where models are stored. Read-only and offline.

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    /// Dedicated VRAM in bytes; `None` for unified memory (Apple Silicon) or unknown.
    pub vram_bytes: Option<u64>,
    /// "metal" | "vulkan" | "cpu"
    pub backend: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub os: String,
    pub arch: String,
    pub cpu_brand: String,
    pub cpu_cores: usize,
    pub total_ram_bytes: u64,
    pub available_ram_bytes: u64,
    pub apple_silicon: bool,
    pub gpus: Vec<GpuInfo>,
    /// Free space on the volume holding the app-data (model) directory.
    pub free_disk_bytes: u64,
}

pub fn detect(models_dir: &Path) -> HardwareInfo {
    use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};
    let sys = System::new_with_specifics(
        RefreshKind::nothing()
            .with_memory(MemoryRefreshKind::nothing().with_ram())
            .with_cpu(CpuRefreshKind::nothing()),
    )
    .map_err(|e| log::warn!("hardware detection unavailable: {e}"))
    .ok();
    let cpu_brand = sys
        .as_ref()
        .and_then(|s| s.cpus().first())
        .map(|c| c.brand().trim().to_string())
        .filter(|b| !b.is_empty())
        .unwrap_or_else(|| "Unknown CPU".into());
    let apple_silicon = cfg!(all(target_os = "macos", target_arch = "aarch64"));

    HardwareInfo {
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        cpu_brand,
        cpu_cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        total_ram_bytes: sys.as_ref().map(|s| s.total_memory()).unwrap_or(0),
        available_ram_bytes: sys.as_ref().map(|s| s.available_memory()).unwrap_or(0),
        apple_silicon,
        gpus: detect_gpus(apple_silicon),
        free_disk_bytes: free_space(models_dir),
    }
}

/// Free bytes on the disk whose mount point is the longest prefix of `path`.
pub fn free_space(path: &Path) -> u64 {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list() else {
        return 0;
    };
    let target = path
        .ancestors()
        .find_map(|p| std::fs::canonicalize(p).ok())
        .unwrap_or_else(|| path.to_path_buf());
    disks
        .iter()
        .filter(|d| target.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space())
        .unwrap_or(0)
}

#[cfg(target_os = "macos")]
fn detect_gpus(apple_silicon: bool) -> Vec<GpuInfo> {
    let name = if apple_silicon {
        "Apple Silicon GPU"
    } else {
        "Metal GPU"
    };
    vec![GpuInfo {
        name: name.into(),
        vram_bytes: None,
        backend: "metal".into(),
    }]
}

#[cfg(windows)]
fn detect_gpus(_apple_silicon: bool) -> Vec<GpuInfo> {
    use windows::Win32::Graphics::Dxgi::{
        CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1,
    };
    let mut out = Vec::new();
    // SAFETY: plain COM enumeration; every returned interface is dropped by the wrapper.
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return out;
        };
        let mut i = 0;
        while let Ok(adapter) = factory.EnumAdapters1(i) {
            i += 1;
            let Ok(desc) = adapter.GetDesc1() else {
                continue;
            };
            if desc.Flags & (DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0 {
                continue; // "Microsoft Basic Render Driver"
            }
            let len = desc
                .Description
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(desc.Description.len());
            out.push(GpuInfo {
                name: String::from_utf16_lossy(&desc.Description[..len]),
                vram_bytes: Some(desc.DedicatedVideoMemory as u64).filter(|&v| v > 0),
                backend: "vulkan".into(),
            });
        }
    }
    out
}

#[cfg(not(any(target_os = "macos", windows)))]
fn detect_gpus(_apple_silicon: bool) -> Vec<GpuInfo> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_sane_values() {
        let dir = tempfile::tempdir().unwrap();
        let hw = detect(dir.path());
        assert!(hw.total_ram_bytes > 512 * 1024 * 1024);
        assert!(hw.cpu_cores >= 1);
        assert!(hw.free_disk_bytes > 0, "free space on temp dir volume");
    }

    #[test]
    fn free_space_of_missing_dir_uses_nearest_existing_parent() {
        let dir = tempfile::tempdir().unwrap();
        assert!(free_space(&dir.path().join("not/yet/created")) > 0);
    }
}
