//! Hardware -> compatibility checks -> available presets -> recommendation.
//!
//! CoolFox itself has no automatic profile selection (verified in the repository), so these
//! rules are the LAUNCHER's, and they are conservative and explained:
//!   * hard blockers are only what the README requires (D3D12, SM 6.6, mesh shaders, AVX2);
//!   * the default recommendation is the README's default profile, `pareto-residency`;
//!   * an unverified preset is recommended only for the case it was written for (6 GB cards),
//!     always with explicit warnings.

use serde::Serialize;

use crate::hardware::{GpuVendor, HardwareInfo, Probed, GIB};
use crate::preset::{self, Preset, PresetOptions};

/// 6 GB cards report 6144 MiB; 6.5 GiB leaves headroom without catching 8 GB cards.
pub const SIX_GB_MAX_VRAM: u64 = GIB * 13 / 2;
/// README: "64 GB of RAM recommended" (usable RAM reads a little under 64 GiB).
pub const RECOMMENDED_RAM: u64 = 60 * GIB;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", content = "why", rename_all = "kebab-case")]
pub enum Compat {
    Compatible,
    Incompatible(String),
    /// Could not be determined (some hardware facts are Unknown).
    Unknown(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reason {
    pub text: String,
    /// `true` = a fact that was really detected and satisfies the requirement.
    pub satisfied: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecommendedPreset {
    pub preset: Preset,
    pub confidence: Confidence,
    pub reasons: Vec<Reason>,
    pub warnings: Vec<String>,
    pub alternatives: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Recommendation {
    pub recommended: Option<RecommendedPreset>,
    /// Why nothing can be recommended (empty when something is).
    pub blockers: Vec<String>,
}

struct Facts {
    blockers: Vec<String>,
    unknowns: Vec<String>,
    reasons: Vec<Reason>,
}

fn gather(hw: &HardwareInfo) -> Facts {
    let mut f = Facts { blockers: vec![], unknowns: vec![], reasons: vec![] };
    let check = |label: &str, v: &Probed<bool>, f: &mut Facts| match v {
        Probed::Known(true) => f.reasons.push(Reason { text: format!("{label} detected"), satisfied: true }),
        Probed::Known(false) => f.blockers.push(format!("{label} is not supported by this GPU")),
        Probed::Unknown => f.unknowns.push(format!("{label} could not be checked")),
    };
    match hw.primary_gpu() {
        None if hw.gpus.is_empty() => f.unknowns.push("No GPU information is available".into()),
        None => f.blockers.push("Only software adapters were found; a hardware Direct3D 12 GPU is required".into()),
        Some(g) => {
            f.reasons.push(Reason { text: format!("GPU detected: {}", g.name), satisfied: true });
            check("Direct3D 12", &g.capabilities.d3d12, &mut f);
            check("Shader model 6.6", &g.capabilities.shader_model_6_6, &mut f);
            check("Mesh shaders", &g.capabilities.mesh_shader, &mut f);
            match g.dedicated_vram_bytes {
                Probed::Known(b) => f.reasons.push(Reason { text: format!("{} GB dedicated VRAM", gib_text(b)), satisfied: true }),
                Probed::Unknown => f.unknowns.push("VRAM could not be read".into()),
            }
        }
    }
    check("AVX2", &hw.cpu.avx2, &mut f);
    f
}

pub fn gib_text(bytes: u64) -> String {
    let g = bytes as f64 / GIB as f64;
    if (g - g.round()).abs() < 0.05 { format!("{}", g.round() as u64) } else { format!("{g:.1}") }
}

/// Is this preset usable on this hardware?
pub fn compatibility(p: &Preset, hw: &HardwareInfo) -> Compat {
    let facts = gather(hw);
    if let Some(b) = facts.blockers.first() {
        return Compat::Incompatible(b.clone());
    }
    if !p.supported_hardware.vendors.is_empty() {
        match hw.primary_gpu().map(|g| g.vendor) {
            Some(v) if p.supported_hardware.vendors.contains(&v) => {}
            Some(v) => return Compat::Incompatible(format!("written for {:?} GPUs; this one is {:?}", p.supported_hardware.vendors, v)),
            None => return Compat::Unknown("the GPU vendor is not known".into()),
        }
    }
    match facts.unknowns.first() {
        Some(u) => Compat::Unknown(u.clone()),
        None => Compat::Compatible,
    }
}

pub fn recommend(hw: &HardwareInfo) -> Recommendation {
    let facts = gather(hw);
    if !facts.blockers.is_empty() {
        return Recommendation { recommended: None, blockers: facts.blockers };
    }
    let gpu = hw.primary_gpu();
    let vram = gpu.and_then(|g| g.dedicated_vram_bytes.known().copied());
    let small_card = vram.map(|v| v <= SIX_GB_MAX_VRAM).unwrap_or(false);
    let id = if small_card { "6gb" } else { "pareto-residency" };
    let chosen = preset::preset(id, &PresetOptions::default()).expect("catalog preset");

    let mut reasons = facts.reasons;
    let mut warnings: Vec<String> = facts.unknowns.iter().map(|u| format!("{u}; the recommendation may not fit")).collect();
    if small_card {
        reasons.push(Reason { text: "Dedicated VRAM is 6 GB or less, the case this preset was written for".into(), satisfied: true });
    } else {
        reasons.push(Reason { text: "Default profile documented in the README".into(), satisfied: true });
    }
    if chosen.experimental() {
        warnings.insert(0, "Experimental".into());
        warnings.insert(1, "Not validated by the repository".into());
        warnings.push(chosen.source.note.clone());
    }
    if let Some(&total) = hw.ram.total_bytes.known() {
        if total < RECOMMENDED_RAM {
            warnings.push(format!(
                "{} GB of RAM detected; the README recommends 64 GB (the title used 40-46 GB of private memory in its tests)",
                gib_text(total)
            ));
        }
    } else {
        warnings.push("RAM could not be read".into());
    }
    let mut alternatives: Vec<String> = vec![];
    for alt in ["pareto-residency", "safe", "raytracing"] {
        if alt != id {
            alternatives.push(alt.into());
        }
    }
    if gpu.map(|g| g.vendor) == Some(GpuVendor::Nvidia) {
        alternatives.push("nvidia".into());
    }
    let confidence = match facts.unknowns.len() {
        _ if gpu.is_none() => Confidence::Low,
        0 => Confidence::High,
        1 | 2 => Confidence::Medium,
        _ => Confidence::Low,
    };
    Recommendation { recommended: Some(RecommendedPreset { preset: chosen, confidence, reasons, warnings, alternatives }), blockers: vec![] }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::hardware::{CpuInfo, GpuCapabilities, GpuInfo, RamInfo};

    pub fn gpu(vendor: GpuVendor, vram_gib: Option<u64>, caps: (bool, bool, bool)) -> GpuInfo {
        GpuInfo {
            name: "Test GPU".into(),
            vendor,
            dedicated_vram_bytes: vram_gib.map(|g| Probed::Known(g * GIB)).unwrap_or(Probed::Unknown),
            driver_version: Probed::Unknown,
            software: false,
            capabilities: GpuCapabilities {
                d3d12: Probed::Known(caps.0),
                highest_shader_model: Probed::Unknown,
                shader_model_6_6: Probed::Known(caps.1),
                mesh_shader: Probed::Known(caps.2),
            },
        }
    }

    pub fn hw(g: GpuInfo, ram_gib: u64) -> HardwareInfo {
        HardwareInfo {
            gpus: vec![g],
            cpu: CpuInfo { avx2: Probed::Known(true), ..Default::default() },
            ram: RamInfo { total_bytes: Probed::Known(ram_gib * GIB), available_bytes: Probed::Unknown },
            os: Probed::Unknown,
        }
    }

    #[test]
    fn capable_16gb_card_gets_the_readme_default_with_high_confidence() {
        let r = recommend(&hw(gpu(GpuVendor::Nvidia, Some(16), (true, true, true)), 64));
        let rec = r.recommended.unwrap();
        assert_eq!(rec.preset.id, "pareto-residency");
        assert_eq!(rec.confidence, Confidence::High);
        assert!(rec.warnings.is_empty());
        assert!(rec.reasons.iter().any(|r| r.text == "16 GB dedicated VRAM"));
        assert!(rec.alternatives.contains(&"nvidia".to_string()));
    }

    #[test]
    fn six_gb_card_gets_the_6gb_preset_flagged_experimental() {
        let rec = recommend(&hw(gpu(GpuVendor::Nvidia, Some(6), (true, true, true)), 16)).recommended.unwrap();
        assert_eq!(rec.preset.id, "6gb");
        assert!(rec.warnings.contains(&"Experimental".to_string()));
        assert!(rec.warnings.contains(&"Not validated by the repository".to_string()));
        assert!(rec.warnings.iter().any(|w| w.contains("64 GB")));
    }

    #[test]
    fn eight_gb_card_is_not_treated_as_a_6gb_card() {
        let rec = recommend(&hw(gpu(GpuVendor::Amd, Some(8), (true, true, true)), 64)).recommended.unwrap();
        assert_eq!(rec.preset.id, "pareto-residency");
    }

    #[test]
    fn missing_required_capability_blocks_any_recommendation() {
        let r = recommend(&hw(gpu(GpuVendor::Nvidia, Some(8), (true, true, false)), 64));
        assert!(r.recommended.is_none());
        assert!(r.blockers[0].contains("Mesh shaders"));
    }

    #[test]
    fn unknowns_lower_confidence_and_warn_instead_of_guessing() {
        let mut g = gpu(GpuVendor::Amd, None, (true, true, true));
        g.capabilities.mesh_shader = Probed::Unknown;
        let rec = recommend(&hw(g, 64)).recommended.unwrap();
        assert_eq!(rec.confidence, Confidence::Medium);
        assert_eq!(rec.preset.id, "pareto-residency");
        assert_eq!(rec.warnings.len(), 2);
    }

    #[test]
    fn no_information_at_all_is_low_confidence_not_a_blocker() {
        let rec = recommend(&HardwareInfo::default()).recommended.unwrap();
        assert_eq!(rec.confidence, Confidence::Low);
    }

    #[test]
    fn software_only_adapters_block() {
        let mut g = gpu(GpuVendor::Microsoft, Some(0), (true, true, true));
        g.software = true;
        assert!(recommend(&hw(g, 64)).recommended.is_none());
    }

    #[test]
    fn nvidia_preset_is_incompatible_with_an_amd_gpu() {
        let p = preset::preset("nvidia", &PresetOptions::default()).unwrap();
        let amd = hw(gpu(GpuVendor::Amd, Some(24), (true, true, true)), 64);
        assert!(matches!(compatibility(&p, &amd), Compat::Incompatible(_)));
        let nv = hw(gpu(GpuVendor::Nvidia, Some(12), (true, true, true)), 64);
        assert_eq!(compatibility(&p, &nv), Compat::Compatible);
    }

    #[test]
    fn gib_formatting() {
        assert_eq!(gib_text(16 * GIB), "16");
        assert_eq!(gib_text(GIB * 3 / 2), "1.5");
    }
}
