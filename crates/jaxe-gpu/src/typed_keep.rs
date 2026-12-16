//! Typed D3D12 ownership held by a recording until its normal retirement.
//! Only the interfaces actually retained by a host list are accepted.

use windows::Win32::Graphics::Direct3D12::{
    ID3D12DescriptorHeap, ID3D12PipelineState, ID3D12Resource, ID3D12RootSignature,
};
use windows::core::Interface;

// These fields are owned for their Drop, not inspected during recording.
#[allow(dead_code)]
pub(crate) enum Keep {
    Resource(ID3D12Resource),
    Pipeline(ID3D12PipelineState),
    Root(ID3D12RootSignature),
    Heap(ID3D12DescriptorHeap),
}

mod sealed {
    pub trait Sealed {}
}

pub(crate) trait Retain: Interface + sealed::Sealed {
    fn retained(&self) -> Keep;
}

macro_rules! retained {
    ($interface:ty, $variant:ident) => {
        impl sealed::Sealed for $interface {}
        impl Retain for $interface {
            fn retained(&self) -> Keep {
                Keep::$variant(self.clone())
            }
        }
    };
}

retained!(ID3D12Resource, Resource);
retained!(ID3D12PipelineState, Pipeline);
retained!(ID3D12RootSignature, Root);
retained!(ID3D12DescriptorHeap, Heap);

// This is checked in ordinary and diagnostic builds. No new unsafe Send
// or Sync implementation is needed for the typed ownership itself.
const _: fn() = || {
    fn assert_send<T: Send>() {}
    assert_send::<Keep>();
};

#[cfg(test)]
pub(crate) fn warp_resource() -> (windows::Win32::Graphics::Direct3D12::ID3D12Device, ID3D12Resource) {
    use windows::Win32::Graphics::{
        Direct3D::D3D_FEATURE_LEVEL_12_0, Direct3D12::*, Dxgi::*, Dxgi::Common::*,
    };
    // SAFETY: an isolated software device and a disposable buffer, with
    // valid heap/description and output storage. No title or GPU work.
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter: IDXGIAdapter = factory.EnumWarpAdapter().unwrap();
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).unwrap();
        let device = device.unwrap();
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            CreationNodeMask: 1,
            VisibleNodeMask: 1,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 4096,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut resource: Option<ID3D12Resource> = None;
        device.CreateCommittedResource(
            &heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut resource,
        ).unwrap();
        (device, resource.unwrap())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_keep_warp_survives_caller_drop_and_moves_between_threads() {
        let (_device, resource) = warp_resource();
        let original = resource.as_raw() as usize;
        let retained = resource.retained();
        drop(resource);
        // The retained typed handle is the only explicit resource owner.
        std::thread::spawn(move || {
            let Keep::Resource(resource) = retained else { panic!("wrong retained type") };
            assert_eq!(resource.as_raw() as usize, original);
            // SAFETY: the typed reference owns the still-live buffer.
            assert_eq!(unsafe { resource.GetDesc() }.Width, 4096);
        }).join().unwrap();
    }
}
