//! A demonstration of NEON on Armv8-R AArch64
//!
//! Based on the Adler-32 example in the article [*Optimizing Image Processing with Neon
//! Intrinsics*][neon] by Arm.
//!
//! [neon]: https://support.arm.com/documentation/101964/0300/Overview-of-Neon-technology?lang=en

// Copyright (C) 1995-2011, 2016 Mark Adler
// Copyright (C) 2017 ARM Holdings Inc.
// Authors: Adenilson Cavalcanti <adenilson.cavalcanti@arm.com>
//          Simon Hosie <simon.hosie@arm.com>
// This software is provided 'as-is', without any express or implied
// warranty.  In no event will the authors be held liable for any damages
// arising from the use of this software.
// Permission is granted to anyone to use this software for any purpose,
// including commercial applications, and to alter it and redistribute it
// freely, subject to the following restrictions:
// 1. The origin of this software must not be misrepresented; you must not
//  claim that you wrote the original software. If you use this software
//    in a product, an acknowledgment in the product documentation would be
//    appreciated but is not required.
// 2. Altered source versions must be plainly marked as such, and must not be misrepresented as
//    being the original software.
// 3. This notice may not be removed or altered from any source distribution.

#![no_std]
#![no_main]

use core::sync::atomic::{Ordering::SeqCst, compiler_fence};

use aarch64_pmsa_rt::{ExceptionHandlers, entry, exception_handlers};
use semihosting::{println, process};

entry!(main);

/// Sample input data for the benchmark.
///
/// Has an Adler-32 value of [`SAMPLE_DATA_ADLER32`].
static SAMPLE_DATA: &[u8] = include_bytes!("../../sample.dat");

/// The expected Adler-32 value of [`SAMPLE_DATA`]
///
/// Computed using Python 3:
///
/// ```console
/// >>> import zlib
/// >>> hex(zlib.adler32(open("sample.dat", "rb").read()))
/// '0xaf5ff16a'
/// ```
const SAMPLE_DATA_ADLER32: u32 = 0xaf5ff16a;

/// Entry point to our program
///
/// Runs a benchmark with each Adler-32 routine.
fn main() -> ! {
    println!("Adler-32 NEON demo");
    let armv8_r::Peripherals { el2_phys_timer, .. } = armv8_r::Peripherals::take();

    for (routine, name) in [
        #[cfg(feature = "neon-c")]
        (adler32_simple_c as _, "adler32_simple_c"),
        (adler32_simple as _, "adler32_simple"),
        (adler32_updated as _, "adler32_updated"),
        (adler32_neon as _, "adler32_neon"),
    ] {
        benchmark(routine, name, &el2_phys_timer);
    }

    process::exit(0)
}

/// Benchmark an Adler-32 routine
///
/// Calculates the Adler-32 value for [`SAMPLE_DATA`], and times how long it takes using
/// the given timer.
#[inline(never)]
fn benchmark<T>(routine: fn(&[u8]) -> u32, name: &str, timer: &T)
where
    T: aarch64_cpu::generic_timer::GenericTimer,
{
    println!("**************************");
    println!("Starting benchmark of {name}...");
    let start = timer.counter();
    compiler_fence(SeqCst);

    let adler32 = core::hint::black_box(routine(SAMPLE_DATA));

    compiler_fence(SeqCst);
    let end = timer.counter();
    println!("Finished benchmark of {name}! Calculated 0x{:08x}", adler32);

    if adler32 != SAMPLE_DATA_ADLER32 {
        println!("Checksum mismatch!!");
    }

    let elapsed = end.wrapping_sub(start);

    let seconds = elapsed as f64 / 100.0e6;
    let bytes_per_second = SAMPLE_DATA.len() as f64 / seconds;
    println!(
        "{name} took {} clock ticks ({:.03} seconds at 100 MHz, or {:.1} MiB/second)",
        elapsed,
        seconds,
        bytes_per_second / (1024.0 * 1024.0)
    );
}

/// Modulo constant for Adler-32
///
/// Used by all the Adler-32 algorithms.
const MOD_ADLER: u32 = 65521;

/// A simplistic implementation of the Adler-32 algorithm
#[unsafe(no_mangle)]
pub fn adler32_simple(buf: &[u8]) -> u32 {
    let mut a = 1;
    let mut b = 0;
    for &datum in buf.iter() {
        a = (a + (datum as u32)) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }

    (b << 16) | a
}

/// Call the C version from `adler.c`
#[unsafe(no_mangle)]
#[cfg(feature = "neon-c")]
pub fn adler32_simple_c(buf: &[u8]) -> u32 {
    unsafe extern "C" {
        fn libadler_simple(buf: *const u8, len: usize) -> u32;
    }

    unsafe { libadler_simple(buf.as_ptr(), buf.len()) }
}

/// A slightly optimised implementation of the Adler-32 algorithm
///
/// We just moved the modulo out of the hot loop.
#[unsafe(no_mangle)]
pub fn adler32_updated(buf: &[u8]) -> u32 {
    // This is the threshold where doing accumulation may overflow.
    const M_NMAX: usize = 5552;

    let mut a = 1;
    let mut b = 0;
    for chunk in buf.chunks(M_NMAX) {
        for &datum in chunk.iter() {
            a += datum as u32;
            b += a;
        }
        a %= MOD_ADLER;
        b %= MOD_ADLER;
    }

    (b << 16) | a
}

/// A NEON optimised implementation of the Adler-32 algorithm
#[unsafe(no_mangle)]
pub fn adler32_neon(buf: &[u8]) -> u32 {
    let mut state = Adler32Neon::new();
    state.update(buf);
    state.finish()
}

/// A fast implementation of `vld1q_u8`
///
/// The `core::arch::aarch64::vld1q_u8` compiles to a `memcpy` on this platform
/// which gives poor performance. This function is an `asm!` block that
/// does a single `LD1 v0.16B, [x0]` instruction instead.
///
/// It improves performance from 32.1 MiB/second to 159.0 MiB/second.
#[inline(always)]
#[allow(unused)]
unsafe fn fast_vld1q_u8(ptr: *const u8) -> core::arch::aarch64::uint8x16_t {
    let mut out: core::arch::aarch64::uint8x16_t;
    unsafe {
        core::arch::asm!("LD1 {{ {0:v}.16B }}, [{1}]", out(vreg) out, in(reg) ptr);
    }
    out
}

/// State for the NEON optimised version of Adler-32
#[derive(Debug, Clone)]
pub struct Adler32Neon {
    a: u32,
    b: u32,
}

impl Adler32Neon {
    /// This is the threshold where doing accumulation may overflow.
    const M_NMAX: usize = 5552;

    /// Create a new `Adler32Neon` calculator
    pub const fn new() -> Self {
        Adler32Neon { a: 1, b: 0 }
    }

    /// Run the given buffer through the algorithm
    ///
    /// The buffer can be any length.
    pub fn update(&mut self, buf: &[u8]) {
        for chunk in buf.chunks(Self::M_NMAX) {
            // Safety: there is also a non-neon version of this function available
            unsafe {
                self.update_chunk(chunk);
            }
            self.a %= MOD_ADLER;
            self.b %= MOD_ADLER;
        }
    }
    /// Compute the final 32-bit value
    pub const fn finish(self) -> u32 {
        (self.b << 16) + self.a
    }

    /// Update state with the given buffer, using NEON intrinsics.
    ///
    /// The input `buf` must be no longer than `Self::M_NMAX`, otherwise errors may occur.
    #[cfg(target_feature = "neon")]
    #[target_feature(enable = "neon")]
    fn update_chunk(&mut self, buf: &[u8]) {
        use core::arch::aarch64::{
            uint8x8_t, uint8x16_t, uint32x4_t, vaddq_u32, vdupq_n_u32, vget_high_u8, vget_high_u32,
            vget_lane_u32, vget_low_u8, vget_low_u32, vmlal_u8, vmull_u8, vpadalq_u8, vpadalq_u16,
            vpadd_u32, vpaddlq_u8, vsetq_lane_u32, vshlq_n_u32,
        };

        // Pick which routine you want to use
        // use core::arch::aarch64::vld1q_u8;
        use fast_vld1q_u8 as vld1q_u8;

        static TAPS: [u8; 32] = [
            32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17, 16, 15, 14, 13, 12, 11,
            10, 9, 8, 7, 6, 5, 4, 3, 2, 1,
        ];

        let mut len = buf.len();
        let mut p = buf.as_ptr();

        {
            // Safety: TAPS is at least 16 bytes long
            let t0: uint8x16_t = unsafe { vld1q_u8(TAPS.as_ptr()) };
            // Safety: TAPS is at least 32 bytes long
            let t1: uint8x16_t = unsafe { vld1q_u8(TAPS.as_ptr().offset(16)) };
            let n_first_low: uint8x8_t = vget_low_u8(t0);
            let n_first_high: uint8x8_t = vget_high_u8(t0);
            let n_second_low: uint8x8_t = vget_low_u8(t1);
            let n_second_high: uint8x8_t = vget_high_u8(t1);

            let mut adacc: uint32x4_t = vdupq_n_u32(0);
            let mut s2acc: uint32x4_t = vdupq_n_u32(0);
            adacc = vsetq_lane_u32(self.a, adacc, 0);
            s2acc = vsetq_lane_u32(self.b, s2acc, 1);

            // Think of it as a vectorized form of the code implemented to
            // handle the tail (or a DO16 on steroids). But in this case
            // we handle 32 elements and better exploit the pipeline.
            while len >= 32 {
                // Safety: We checked p has at least 16 bytes remaining
                let d0 = unsafe { vld1q_u8(p) };
                // Safety: We checked p has at least 32 bytes remaining
                let d1 = unsafe { vld1q_u8(p.offset(16)) };
                s2acc = vaddq_u32(s2acc, vshlq_n_u32(adacc, 5));
                let adler = vpaddlq_u8(d0);
                let adler = vpadalq_u8(adler, d1);
                let mut sum2 = vmull_u8(n_first_low, vget_low_u8(d0));
                sum2 = vmlal_u8(sum2, n_first_high, vget_high_u8(d0));
                sum2 = vmlal_u8(sum2, n_second_low, vget_low_u8(d1));
                sum2 = vmlal_u8(sum2, n_second_high, vget_high_u8(d1));
                adacc = vpadalq_u16(adacc, adler);
                s2acc = vpadalq_u16(s2acc, sum2);
                // Safety: we check len before we use p in the next loop iteration
                p = unsafe { p.offset(32) };
                len = len.saturating_sub(32);
            }

            // This is the same as before, but we only handle 16 elements as
            // we are almost done.
            while len >= 16 {
                // Safety: We checked p has at least 16 bytes remaining
                let d0 = unsafe { vld1q_u8(p) };
                s2acc = vaddq_u32(s2acc, vshlq_n_u32(adacc, 4));
                let adler = vpaddlq_u8(d0);
                let mut sum2 = vmull_u8(n_second_low, vget_low_u8(d0));
                sum2 = vmlal_u8(sum2, n_second_high, vget_high_u8(d0));
                adacc = vpadalq_u16(adacc, adler);
                s2acc = vpadalq_u16(s2acc, sum2);
                // Safety: we check len before we use p in the next loop iteration
                p = unsafe { p.offset(16) };
                len = len.saturating_sub(16);
            }

            // Combine the accumulated components (adler and sum2).
            let adacc2 = vpadd_u32(vget_low_u32(adacc), vget_high_u32(adacc));
            let s2acc2 = vpadd_u32(vget_low_u32(s2acc), vget_high_u32(s2acc));
            let a_s = vpadd_u32(adacc2, s2acc2);

            // Store the results
            self.a = vget_lane_u32(a_s, 0);
            self.b = vget_lane_u32(a_s, 1);
        }

        // do the remainder without NEON
        for datum in &buf[buf.len() - len..] {
            self.a += u32::from(*datum);
            self.b += self.a;
        }
    }

    #[cfg(not(target_feature = "neon"))]
    fn update_chunk(&mut self, buf: &[u8]) {
        for datum in buf.iter() {
            self.a += u32::from(*datum);
            self.b += self.a;
        }
    }
}

impl Default for Adler32Neon {
    fn default() -> Self {
        Self::new()
    }
}

// needed by aarch64-rt even when not used
exception_handlers!(Exceptions);
struct Exceptions;
impl ExceptionHandlers for Exceptions {}
