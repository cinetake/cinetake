//! Serialize native descriptor-heap creation and owning COM-reference release.
//!
//! Some DX12 SDK-layer versions release a heap's native storage before removing
//! its descriptor-address registration. A concurrent heap creation can reuse
//! that address inside the release/unregister window. This lock excludes that
//! overlap between the heap lifetimes owned by this HAL; it does not serialize
//! descriptor writes, command encoding, submissions, or device lifetimes.

use core::mem::ManuallyDrop;

use parking_lot::Mutex;
use windows::Win32::Graphics::Direct3D12;

use crate::auxil::dxgi::result::HResult as _;

// One lock across devices and instances: different HAL devices can refer to the
// same native device. Do not replace this with a per-device or allocator lock.
static LIFECYCLE: Mutex<()> = Mutex::new(());

/// The only owning native descriptor-heap field in this HAL.
///
/// There is deliberately no Clone, Deref, or ownership-extraction API. Borrowed
/// access is confined to descriptor handles and the audited, non-final temporary
/// references passed to SetDescriptorHeaps in command.rs.
pub(super) struct DescriptorHeap {
    raw: ManuallyDrop<Direct3D12::ID3D12DescriptorHeap>,
}

impl DescriptorHeap {
    pub(super) fn new(
        device: &Direct3D12::ID3D12Device,
        desc: &Direct3D12::D3D12_DESCRIPTOR_HEAP_DESC,
        description: &str,
    ) -> Result<Self, crate::DeviceError> {
        let _lifecycle = LIFECYCLE.lock();
        // SAFETY: the descriptor is borrowed for the synchronous native call;
        // the returned owning reference is immediately retained by this wrapper.
        let raw = unsafe { device.CreateDescriptorHeap::<Direct3D12::ID3D12DescriptorHeap>(desc) }
            .into_device_result(description)?;
        Ok(Self {
            raw: ManuallyDrop::new(raw),
        })
    }

    pub(super) fn as_raw(&self) -> &Direct3D12::ID3D12DescriptorHeap {
        &self.raw
    }
}

impl Drop for DescriptorHeap {
    fn drop(&mut self) {
        let _lifecycle = LIFECYCLE.lock();
        // SAFETY: this is the wrapper's sole owning field, initialized once and
        // never moved out. Drop it explicitly while the guard still exists:
        // ordinary field autodrop would happen after this guard was released.
        unsafe { ManuallyDrop::drop(&mut self.raw) };
    }
}
