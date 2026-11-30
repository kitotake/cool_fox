//! Portable CPU facts: AVX2 and the brand string come from the CPU itself (CPUID), the logical
//! core count from std. Physical cores are filled in by the Windows probe only.

use super::{CpuInfo, Probed};

pub fn probe_cpu() -> CpuInfo {
    CpuInfo {
        name: Probed::from_option(brand_string()),
        logical_cores: Probed::from_option(
            std::thread::available_parallelism().ok().map(|n| n.get() as u32),
        ),
        physical_cores: Probed::Unknown,
        avx2: avx2(),
    }
}

#[cfg(target_arch = "x86_64")]
fn avx2() -> Probed<bool> {
    Probed::Known(std::is_x86_feature_detected!("avx2"))
}

#[cfg(not(target_arch = "x86_64"))]
fn avx2() -> Probed<bool> {
    Probed::Known(false)
}

#[cfg(target_arch = "x86_64")]
fn brand_string() -> Option<String> {
    use std::arch::x86_64::__cpuid;
    // SAFETY: CPUID is available on every x86_64 CPU. (`__cpuid` is a safe fn on recent
    // toolchains and unsafe on older ones, hence the allow.)
    #[allow(unused_unsafe)]
    unsafe {
        if __cpuid(0x8000_0000).eax < 0x8000_0004 {
            return None;
        }
        let mut bytes = Vec::with_capacity(48);
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            let r = __cpuid(leaf);
            for reg in [r.eax, r.ebx, r.ecx, r.edx] {
                bytes.extend_from_slice(&reg.to_le_bytes());
            }
        }
        let s = String::from_utf8_lossy(&bytes).trim_matches(|c: char| c == '\0' || c.is_whitespace()).to_string();
        let s = s.replace("(R)", "").replace("(TM)", "").split_whitespace().collect::<Vec<_>>().join(" ");
        (!s.is_empty()).then_some(s)
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn brand_string() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn logical_cores_are_reported() {
        assert!(super::probe_cpu().logical_cores.known().is_some());
    }
}
