//! Real Windows detection: DXGI for adapters/VRAM/driver, D3D12 for the capabilities VIctory
//! needs (D3D12, shader model 6.6, mesh shaders), Win32 for RAM and physical cores.
//!
//! This file is compiled only on Windows. Anything a call cannot answer stays `Unknown`.

use std::ffi::c_void;
use std::mem::size_of;

use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::{D3D_FEATURE_LEVEL_11_0, D3D_SHADER_MODEL};
use windows::Win32::Graphics::Direct3D12::{
    D3D12CreateDevice, ID3D12Device, D3D12_FEATURE_D3D12_OPTIONS7, D3D12_FEATURE_DATA_D3D12_OPTIONS7,
    D3D12_FEATURE_DATA_SHADER_MODEL, D3D12_FEATURE_SHADER_MODEL, D3D12_MESH_SHADER_TIER_NOT_SUPPORTED,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter1, IDXGIDevice, IDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
};
use windows::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GlobalMemoryStatusEx, MEMORYSTATUSEX, RelationProcessorCore,
    SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};

use super::{probe_cpu, GpuCapabilities, GpuInfo, GpuVendor, HardwareInfo, HardwareProbe, Probed, RamInfo};

pub struct WindowsProbe;

impl HardwareProbe for WindowsProbe {
    fn probe(&self) -> HardwareInfo {
        let mut cpu = probe_cpu();
        cpu.physical_cores = Probed::from_option(physical_cores());
        HardwareInfo { gpus: gpus(), cpu, ram: ram(), os: Probed::Known("Windows".into()) }
    }
}

fn ram() -> RamInfo {
    let mut s = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `s` is a properly sized MEMORYSTATUSEX with dwLength set.
    match unsafe { GlobalMemoryStatusEx(&mut s) } {
        Ok(()) => RamInfo { total_bytes: Probed::Known(s.ullTotalPhys), available_bytes: Probed::Known(s.ullAvailPhys) },
        Err(_) => RamInfo::default(),
    }
}

fn physical_cores() -> Option<u32> {
    let mut len = 0u32;
    // SAFETY: first call only asks for the required buffer size (it is expected to fail).
    unsafe {
        let _ = GetLogicalProcessorInformation(None, &mut len);
    }
    if len == 0 {
        return None;
    }
    let count = len as usize / size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    let mut buf = vec![SYSTEM_LOGICAL_PROCESSOR_INFORMATION::default(); count];
    // SAFETY: `buf` has room for `len` bytes.
    unsafe { GetLogicalProcessorInformation(Some(buf.as_mut_ptr()), &mut len).ok()? };
    let n = buf.iter().filter(|i| i.Relationship == RelationProcessorCore).count() as u32;
    (n > 0).then_some(n)
}

fn gpus() -> Vec<GpuInfo> {
    // SAFETY: plain DXGI factory creation.
    let Ok(factory) = (unsafe { CreateDXGIFactory1::<IDXGIFactory1>() }) else { return vec![] };
    let mut out = Vec::new();
    let mut i = 0;
    // SAFETY: EnumAdapters1 returns an error (DXGI_ERROR_NOT_FOUND) at the end of the list.
    while let Ok(adapter) = unsafe { factory.EnumAdapters1(i) } {
        i += 1;
        if let Some(g) = describe(&adapter) {
            out.push(g);
        }
    }
    out
}

fn describe(adapter: &IDXGIAdapter1) -> Option<GpuInfo> {
    // SAFETY: GetDesc1 fills a plain struct.
    let d = unsafe { adapter.GetDesc1() }.ok()?;
    let len = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
    let name = String::from_utf16_lossy(&d.Description[..len]);
    let vendor = GpuVendor::from_pci_id(d.VendorId);
    let software = d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || vendor == GpuVendor::Microsoft;
    // SAFETY: CheckInterfaceSupport returns the user-mode driver version as a packed i64.
    let driver = unsafe { adapter.CheckInterfaceSupport(&IDXGIDevice::IID) }.ok().map(|v| driver_string(v, vendor));
    Some(GpuInfo {
        name,
        vendor,
        dedicated_vram_bytes: Probed::Known(d.DedicatedVideoMemory as u64),
        driver_version: Probed::from_option(driver),
        software,
        capabilities: capabilities(adapter),
    })
}

/// "31.0.15.4601" (raw UMD version); for NVIDIA also the public number ("546.01").
fn driver_string(v: i64, vendor: GpuVendor) -> String {
    let p = [(v >> 48) & 0xFFFF, (v >> 32) & 0xFFFF, (v >> 16) & 0xFFFF, v & 0xFFFF];
    let raw = format!("{}.{}.{}.{}", p[0], p[1], p[2], p[3]);
    if vendor == GpuVendor::Nvidia {
        let digits = format!("{}{:04}", p[2] % 10, p[3]);
        if digits.len() >= 3 {
            let (a, b) = digits.split_at(digits.len() - 2);
            return format!("{a}.{b} ({raw})");
        }
    }
    raw
}

fn capabilities(adapter: &IDXGIAdapter1) -> GpuCapabilities {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: creates a device on this adapter only to query feature support, then drops it.
    let created = unsafe { D3D12CreateDevice(adapter, D3D_FEATURE_LEVEL_11_0, &mut device) };
    let (Ok(()), Some(device)) = (created, device) else {
        // Creation failed: D3D12 is really not available on this adapter.
        return GpuCapabilities { d3d12: Probed::Known(false), ..Default::default() };
    };
    let mut caps = GpuCapabilities { d3d12: Probed::Known(true), ..Default::default() };

    // Highest shader model: ask for 6.7 downwards (older runtimes reject unknown values).
    for code in [0x67, 0x66, 0x65, 0x64, 0x63, 0x62, 0x61, 0x60, 0x51] {
        let mut sm = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL(code) };
        // SAFETY: the pointer/size describe `sm`.
        let ok = unsafe {
            device.CheckFeatureSupport(
                D3D12_FEATURE_SHADER_MODEL,
                &mut sm as *mut _ as *mut c_void,
                size_of::<D3D12_FEATURE_DATA_SHADER_MODEL>() as u32,
            )
        };
        if ok.is_ok() {
            let hi = sm.HighestShaderModel.0;
            caps.highest_shader_model = Probed::Known(format!("{}.{}", hi >> 4, hi & 0xF));
            caps.shader_model_6_6 = Probed::Known(hi >= 0x66);
            break;
        }
    }

    let mut o7 = D3D12_FEATURE_DATA_D3D12_OPTIONS7::default();
    // SAFETY: the pointer/size describe `o7`.
    let ok = unsafe {
        device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS7,
            &mut o7 as *mut _ as *mut c_void,
            size_of::<D3D12_FEATURE_DATA_D3D12_OPTIONS7>() as u32,
        )
    };
    if ok.is_ok() {
        caps.mesh_shader = Probed::Known(o7.MeshShaderTier != D3D12_MESH_SHADER_TIER_NOT_SUPPORTED);
    }
    caps
}
