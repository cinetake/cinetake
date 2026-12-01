use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
};

thread_local! {
    static BYTES: Cell<Option<usize>> = const { Cell::new(None) };
}

struct Allocator;

fn charge(bytes: usize) {
    let _ = BYTES.try_with(|count| {
        if let Some(value) = count.get() {
            count.set(Some(value.saturating_add(bytes)));
        }
    });
}

// SAFETY: caller pointers/layouts are forwarded unchanged to System. The scoped
// thread-local counter owns no allocations or allocator resources.
unsafe impl GlobalAlloc for Allocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: GlobalAlloc's caller supplies a valid allocation layout.
        unsafe { System.alloc_zeroed(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: pointer/layout came from the forwarded System allocation.
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        charge(size);
        // SAFETY: caller supplies an existing allocation and valid new size.
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static ALLOCATOR: Allocator = Allocator;

struct Scope;
impl Drop for Scope {
    fn drop(&mut self) {
        BYTES.with(|count| count.set(None));
    }
}

pub fn measure<T>(action: impl FnOnce() -> T) -> (T, usize) {
    BYTES.with(|count| {
        assert!(count.get().is_none());
        count.set(Some(0));
    });
    let scope = Scope;
    let result = action();
    let bytes = BYTES.with(|count| count.get().unwrap());
    drop(scope);
    (result, bytes)
}
