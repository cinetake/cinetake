//! Decoder convention for package media without a colour description.
//! Writers always convert RGB to limited-range BT.709 when encoding YUV.

use std::cell::Cell;

thread_local! {
    static BT709: Cell<bool> = const { Cell::new(false) };
}

/// Decodes untagged pictures as limited-range BT.709 at any size on this thread.
pub fn with_bt709<T>(work: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            BT709.with(|convention| convention.set(self.0));
        }
    }
    let _restore = Restore(BT709.with(|convention| convention.replace(true)));
    work()
}

pub(crate) fn bt709() -> bool {
    BT709.with(Cell::get)
}
