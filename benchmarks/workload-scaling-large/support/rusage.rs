//! Per-proof process resource deltas, including all worker threads. The native
//! benchmark runs on 64-bit Linux; unsupported hosts report null explicitly.
use serde_json::{Value, json};

#[derive(Clone, Copy)]
pub struct Sample {
    user_us: i64,
    system_us: i64,
    minor_faults: i64,
    major_faults: i64,
    voluntary_switches: i64,
    involuntary_switches: i64,
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
mod native {
    use super::Sample;
    use std::ffi::{c_int, c_long};
    use std::mem::MaybeUninit;

    #[repr(C)]
    struct Timeval {
        seconds: c_long,
        microseconds: c_long,
    }
    // Linux's 64-bit getrusage ABI: two timevals followed by fourteen longs.
    // Keep the unused fields so the kernel cannot write beyond this buffer.
    #[repr(C)]
    struct Usage {
        user: Timeval,
        system: Timeval,
        maximum_rss: c_long,
        shared_memory_integral: c_long,
        data_memory_integral: c_long,
        stack_memory_integral: c_long,
        minor_faults: c_long,
        major_faults: c_long,
        swaps: c_long,
        input_blocks: c_long,
        output_blocks: c_long,
        sent_messages: c_long,
        received_messages: c_long,
        signals: c_long,
        voluntary_switches: c_long,
        involuntary_switches: c_long,
    }
    const _: () = assert!(std::mem::size_of::<Usage>() == 144);

    unsafe extern "C" {
        fn getrusage(who: c_int, usage: *mut Usage) -> c_int;
    }

    pub(super) fn read() -> Option<Sample> {
        let mut usage = MaybeUninit::<Usage>::uninit();
        // SAFETY: RUSAGE_SELF is 0. The 64-bit Linux ABI above provides a
        // correctly aligned complete output buffer. A successful call writes it.
        if unsafe { getrusage(0, usage.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: getrusage succeeded and initialized the complete structure.
        let usage = unsafe { usage.assume_init() };
        Some(Sample {
            user_us: usage.user.seconds * 1_000_000 + usage.user.microseconds,
            system_us: usage.system.seconds * 1_000_000 + usage.system.microseconds,
            minor_faults: usage.minor_faults,
            major_faults: usage.major_faults,
            voluntary_switches: usage.voluntary_switches,
            involuntary_switches: usage.involuntary_switches,
        })
    }
}

pub fn read() -> Option<Sample> {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        native::read()
    }
    #[cfg(not(all(target_os = "linux", target_pointer_width = "64")))]
    {
        None
    }
}

pub fn difference(before: Option<Sample>, after: Option<Sample>) -> Value {
    let Some((before, after)) = before.zip(after) else {
        return Value::Null;
    };
    json!({
        "user_ms": (after.user_us - before.user_us) as f64 / 1000.,
        "system_ms": (after.system_us - before.system_us) as f64 / 1000.,
        "minor_faults": after.minor_faults - before.minor_faults,
        "major_faults": after.major_faults - before.major_faults,
        "voluntary_context_switches": after.voluntary_switches - before.voluntary_switches,
        "involuntary_context_switches": after.involuntary_switches - before.involuntary_switches,
    })
}
