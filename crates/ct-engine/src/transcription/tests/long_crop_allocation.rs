//! Scoped allocation traffic in the actual source adapter. Fixture chunk storage
//! is excluded explicitly; this is not a peak/RSS/native-memory measurement.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static BYTES: Cell<Option<usize>> = const { Cell::new(None) };
    static INPUT: Cell<bool> = const { Cell::new(false) };
}

struct Allocator;

fn charge(bytes: usize) {
    if INPUT.try_with(Cell::get).unwrap_or(false) {
        return;
    }
    let _ = BYTES.try_with(|count| {
        if let Some(value) = count.get() {
            count.set(Some(value.saturating_add(bytes)));
        }
    });
}

// SAFETY: all layouts and pointers are forwarded unchanged to System. The TLS
// counters allocate nothing and never take ownership of allocator resources.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: the caller supplies the valid allocation layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: the caller supplies the valid allocation layout.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: pointer/layout came from the forwarded System allocation.
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        charge(size);
        // SAFETY: the caller supplies an existing allocation and valid new size.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

struct Measured;
impl Drop for Measured {
    fn drop(&mut self) {
        BYTES.with(|count| count.set(None));
    }
}

pub(super) fn measure<T>(action: impl FnOnce() -> T) -> (T, usize) {
    BYTES.with(|count| {
        assert!(count.get().is_none(), "nested allocation measurement");
        count.set(Some(0));
    });
    let scope = Measured;
    let value = action();
    let bytes = BYTES.with(|count| count.get().unwrap());
    drop(scope);
    (value, bytes)
}

struct FixtureInput(bool);
impl Drop for FixtureInput {
    fn drop(&mut self) {
        INPUT.with(|active| active.set(self.0));
    }
}

/// Called only around constructing the synthetic Reader's returned f32 vector.
/// No production call, continuity/quantization loop or retained vector is inside.
pub(super) fn fixture_input<T>(action: impl FnOnce() -> T) -> T {
    let previous = INPUT.with(|active| active.replace(true));
    let scope = FixtureInput(previous);
    let value = action();
    drop(scope);
    value
}

#[test]
fn allocation_scope_rejects_nested_measurement_and_restores_after_unwind() {
    let nested = std::panic::catch_unwind(|| measure(|| measure(|| ())));
    assert!(nested.is_err());
    let input_panic =
        std::panic::catch_unwind(|| measure(|| fixture_input(|| panic!("owned fixture panic"))));
    assert!(input_panic.is_err());
    let (bytes, charged) = measure(|| vec![17_u8; 256]);
    assert_eq!(bytes, vec![17_u8; 256]);
    assert!(charged >= 256, "measurement must resume after both unwinds");
    let (_, excluded) = measure(|| fixture_input(|| vec![0_u8; 1_024]));
    assert_eq!(excluded, 0, "only fixture construction is excluded");
}
