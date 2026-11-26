//! Heap traffic and start-up time for `--perf`.
//!
//! Rust has no garbage collector - memory is freed at the point the owner goes away - so the
//! thing to watch instead of GC pauses is heap traffic: how many allocations a frame makes and
//! whether the live heap grows. A counting global allocator gives exactly that; the binary
//! installs it (`#[global_allocator]`).

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::{
        OnceLock,
        atomic::{AtomicI64, AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};

static START: OnceLock<Instant> = OnceLock::new();
pub(crate) static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
pub(crate) static ALLOCATED_BYTES: AtomicU64 = AtomicU64::new(0);
static LIVE_BYTES: AtomicI64 = AtomicI64::new(0);

/// The system allocator plus three counters (a few nanoseconds per call).
pub struct CountingAllocator;

// SAFETY: every call is forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size() as u64, Relaxed);
        LIVE_BYTES.fetch_add(layout.size() as i64, Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE_BYTES.fetch_sub(layout.size() as i64, Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        ALLOCATED_BYTES.fetch_add(new_size as u64, Relaxed);
        LIVE_BYTES.fetch_add(new_size as i64 - layout.size() as i64, Relaxed);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

/// Call first thing in `main`: start-up times are measured from here.
pub fn mark_start() {
    START.get_or_init(Instant::now);
}

pub(crate) fn since_start_ms() -> f32 {
    START.get().map(|start| start.elapsed().as_secs_f32() * 1000.0).unwrap_or(0.0)
}

pub(crate) fn live_mb() -> f32 {
    LIVE_BYTES.load(Relaxed) as f32 / (1024.0 * 1024.0)
}
