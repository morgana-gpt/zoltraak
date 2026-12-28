//! Process-wide guard for isolated runs. Never unwind or log inside GlobalAlloc.
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
};

struct Counting<A>(A);

#[global_allocator]
static ALLOCATOR: Counting<System> = Counting(System);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static CALLS: AtomicUsize = AtomicUsize::new(0);

fn count() {
    if ACTIVE.load(SeqCst) {
        CALLS.fetch_add(1, SeqCst);
    }
}

// SAFETY: pass all pointers, layouts and sizes unchanged to the inner allocator.
unsafe impl<A: GlobalAlloc> GlobalAlloc for Counting<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { self.0.alloc(layout) }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        unsafe { self.0.alloc_zeroed(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count();
        unsafe { self.0.realloc(ptr, layout, size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { self.0.dealloc(ptr, layout) }
    }
}

struct Guard;
impl Drop for Guard {
    fn drop(&mut self) {
        ACTIVE.store(false, SeqCst);
    }
}

pub fn measure<T>(run: impl FnOnce() -> T) -> (T, usize) {
    assert!(!ACTIVE.swap(true, SeqCst), "nested allocation guard");
    let guard = Guard;
    let start = CALLS.load(SeqCst);
    let result = run();
    let calls = CALLS.load(SeqCst).wrapping_sub(start);
    drop(guard);
    (result, calls)
}

pub fn check<T>(run: impl FnOnce() -> T) -> T {
    let (result, calls) = measure(run);
    assert_eq!(calls, 0, "WG2 allocated");
    result
}
