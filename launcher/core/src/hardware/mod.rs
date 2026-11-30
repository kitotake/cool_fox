//! Hardware model. Every field is `Probed<T>`: either a value that was really read, or
//! `Unknown`. Nothing in this module ever fills in a plausible-looking guess.

mod cpu;
#[cfg(all(windows, feature = "native-probe"))]
mod windows_probe;

use serde::{Deserialize, Serialize, Serializer};

pub use cpu::probe_cpu;

#[derive(Debug, Clone, PartialEq)]
pub enum Probed<T> {
    Known(T),
    Unknown,
}

impl<T> Probed<T> {
    pub fn known(&self) -> Option<&T> {
        match self {
            Probed::Known(v) => Some(v),
            Probed::Unknown => None,
        }
    }
    pub fn from_option(v: Option<T>) -> Self {
        v.map_or(Probed::Unknown, Probed::Known)
    }
}

impl<T> Default for Probed<T> {
    fn default() -> Self {
        Probed::Unknown
    }
}

impl<T: Serialize> Serialize for Probed<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Probed::Known(v) => v.serialize(s),
            Probed::Unknown => s.serialize_str("Unknown"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GpuVendor {
    Nvidia,
    Amd,
    Intel,
    /// Microsoft Basic Render / WARP (software).
    Microsoft,
    Other,
}

impl GpuVendor {
    pub fn from_pci_id(id: u32) -> Self {
        match id {
            0x10DE => GpuVendor::Nvidia,
            0x1002 | 0x1022 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            0x1414 => GpuVendor::Microsoft,
            _ => GpuVendor::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct GpuCapabilities {
    pub d3d12: Probed<bool>,
    /// e.g. "6.7".
    pub highest_shader_model: Probed<String>,
    pub shader_model_6_6: Probed<bool>,
    pub mesh_shader: Probed<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GpuInfo {
    pub name: String,
    pub vendor: GpuVendor,
    pub dedicated_vram_bytes: Probed<u64>,
    pub driver_version: Probed<String>,
    pub software: bool,
    pub capabilities: GpuCapabilities,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct CpuInfo {
    pub name: Probed<String>,
    pub logical_cores: Probed<u32>,
    pub physical_cores: Probed<u32>,
    pub avx2: Probed<bool>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct RamInfo {
    pub total_bytes: Probed<u64>,
    pub available_bytes: Probed<u64>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct HardwareInfo {
    pub gpus: Vec<GpuInfo>,
    pub cpu: CpuInfo,
    pub ram: RamInfo,
    pub os: Probed<String>,
}

pub const GIB: u64 = 1024 * 1024 * 1024;

impl HardwareInfo {
    /// The adapter CoolFox would most likely use: hardware only, D3D12-capable first, then most VRAM.
    pub fn primary_gpu(&self) -> Option<&GpuInfo> {
        self.gpus.iter().filter(|g| !g.software).max_by_key(|g| {
            let d3d12 = g.capabilities.d3d12 != Probed::Known(false);
            (d3d12, g.dedicated_vram_bytes.known().copied().unwrap_or(0))
        })
    }
}

pub trait HardwareProbe: Send + Sync {
    fn probe(&self) -> HardwareInfo;
}

/// The probe for this build: real on Windows with `native-probe`, honest "Unknown" otherwise.
pub fn default_probe() -> Box<dyn HardwareProbe> {
    #[cfg(all(windows, feature = "native-probe"))]
    {
        Box::new(windows_probe::WindowsProbe)
    }
    #[cfg(not(all(windows, feature = "native-probe")))]
    {
        Box::new(UnavailableProbe)
    }
}

/// CPU data is portable (std + CPUID); GPU/RAM need the Windows probe.
#[allow(dead_code)]
pub struct UnavailableProbe;

impl HardwareProbe for UnavailableProbe {
    fn probe(&self) -> HardwareInfo {
        HardwareInfo { cpu: probe_cpu(), ..Default::default() }
    }
}

/// Test double.
pub struct MockProbe(pub HardwareInfo);

impl HardwareProbe for MockProbe {
    fn probe(&self) -> HardwareInfo {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_serialises_as_the_word_unknown() {
        assert_eq!(serde_json::to_string(&Probed::<u32>::Unknown).unwrap(), "\"Unknown\"");
        assert_eq!(serde_json::to_string(&Probed::Known(4u32)).unwrap(), "4");
    }
    #[test]
    fn vendor_ids() {
        assert_eq!(GpuVendor::from_pci_id(0x10DE), GpuVendor::Nvidia);
        assert_eq!(GpuVendor::from_pci_id(0x1002), GpuVendor::Amd);
        assert_eq!(GpuVendor::from_pci_id(0x1414), GpuVendor::Microsoft);
    }
    #[test]
    fn primary_gpu_ignores_software_and_prefers_vram() {
        let mk = |n: &str, soft: bool, v: u64| GpuInfo {
            name: n.into(),
            vendor: GpuVendor::Other,
            dedicated_vram_bytes: Probed::Known(v),
            driver_version: Probed::Unknown,
            software: soft,
            capabilities: GpuCapabilities::default(),
        };
        let h = HardwareInfo {
            gpus: vec![mk("warp", true, 99 * GIB), mk("a", false, 4 * GIB), mk("b", false, 8 * GIB)],
            ..Default::default()
        };
        assert_eq!(h.primary_gpu().unwrap().name, "b");
        assert!(HardwareInfo::default().primary_gpu().is_none());
    }
}
