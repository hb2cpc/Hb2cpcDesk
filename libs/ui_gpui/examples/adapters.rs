//! Lists the DXGI adapters in the order GPUI's D3D11 renderer tries them, and whether each
//! one gives the device GPUI needs (feature level >= 10.1 with compute shaders).
#[cfg(windows)]
fn main() -> windows::core::Result<()> {
    use windows::Win32::{
        Foundation::HMODULE,
        Graphics::{Direct3D::*, Direct3D11::*, Dxgi::*},
    };
    let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
    for i in 0.. {
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        let desc = unsafe { adapter.GetDesc1()? };
        let name = String::from_utf16_lossy(&desc.Description);
        let software = desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0;
        let mut device = None;
        let mut level = D3D_FEATURE_LEVEL::default();
        let made = unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&[D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1]),
                D3D11_SDK_VERSION,
                Some(&mut device),
                Some(&mut level),
                None,
            )
        };
        let compute = device.as_ref().map(|d: &ID3D11Device| {
            let mut data = D3D11_FEATURE_DATA_D3D10_X_HARDWARE_OPTIONS::default();
            unsafe {
                d.CheckFeatureSupport(
                    D3D11_FEATURE_D3D10_X_HARDWARE_OPTIONS,
                    &mut data as *mut _ as _,
                    std::mem::size_of_val(&data) as u32,
                )
            }
            .is_ok()
                && data.ComputeShaders_Plus_RawAndStructuredBuffers_Via_Shader_4_x.as_bool()
        });
        println!(
            "#{i} {} software={software} device={} level={:#x} compute={:?}",
            name.trim_end_matches('\0'),
            made.is_ok(),
            level.0,
            compute
        );
    }
    Ok(())
}

#[cfg(not(windows))]
fn main() {}
