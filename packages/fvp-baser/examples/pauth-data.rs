//! Pointer Authentication for data pointer protection
// runner: FVP_BaseR_AEMv8R -f FVP_BaseR_AEMv8R.cfg
// ignore: aarch64-unknown-none aarch64-unknown-none-softfloat
// rustflags: -Zbranch-protection=pac-ret,leaf
// features: v8-r

#![no_std]
#![no_main]

use core::arch::asm;
use core::ops;

use aarch64_cpu::registers::{self, Read as _, Write as _};
use aarch64_pmsa_rt::{ExceptionHandlers, alloc_stack, entry, exception_handlers};
use semihosting::{eprintln, println, process};

const SECRET_KEY: u128 = 0xA82D_2BEC_D289_8BAB_F7C4_ABC1_4796_3340;

macro_rules! pauth_box {
    (: $ty:ty = $expr:expr) => {{
        use core::{
            cell::UnsafeCell,
            mem::MaybeUninit,
            sync::atomic::{self, AtomicBool},
        };
        static ONCE: AtomicBool = AtomicBool::new(false);
        static mut VAR: UnsafeCell<MaybeUninit<$ty>> = UnsafeCell::new(MaybeUninit::uninit());

        if ONCE
            .compare_exchange(
                false,
                true,
                atomic::Ordering::Relaxed,
                atomic::Ordering::Relaxed,
            )
            .is_ok()
        {
            unsafe { (&raw mut VAR).cast::<$ty>().write($expr) }
            Some(unsafe { $crate::PauthBox::<$ty>::new((&raw mut VAR).cast()) })
        } else {
            None
        }
    }};
}

entry!(main);

fn main() -> ! {
    // NOTE needs to be called before any `pauth_box!` call otherwise the wrapped pointer will be
    // missing its PAC and will then fail validation in `Deref*` operations
    enable_pauth_data(SECRET_KEY);

    test_pauthed_pointer(pauth_box!(: u64 = 42).unwrap());

    let stack = alloc_stack!(4096).unwrap();
    aarch64_pmsa_rt::drop_exception_level(at_el1, stack)
}

extern "C" fn at_el1() -> ! {
    println!("dropped to EL1");

    test_pauthed_pointer(pauth_box!(: u64 = 24).unwrap());

    process::exit(0)
}

fn test_pauthed_pointer(mut pauthed_ptr: PauthBox<u64>) {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    eprintln!("[EL{el}] pauthed_ptr={pauthed_ptr:?}");

    let peeled_ptr = &*pauthed_ptr as *const _;
    eprintln!("[EL{el}] peeled_ptr={peeled_ptr:?}");

    // can mutate
    *pauthed_ptr += 1;

    // can read
    println!("[EL{el}] data={}", *pauthed_ptr);
}

fn enable_pauth_data(key: u128) {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    assert_eq!(2, el, "PAUTH cannot be enabled from EL1 or lower");

    // APK: allow access to APDAKEY*_EL1 from EL1; and
    // API: allow PAUTH instructions from EL1
    registers::HCR_EL2.modify(
        registers::HCR_EL2::APK::DisableTrapPointerAuthKeyRegsToEl2
            + registers::HCR_EL2::API::DisableTrapPointerAuthInstToEl2,
    );

    registers::APDAKEYLO_EL1.set(key as u64);
    registers::APDAKEYHI_EL1.set((key >> 64) as u64);
    // bit `EnDA` is missing in the declared bitfields so do a
    // manual read-modify-write operation to set it
    let enda_bit = 0;
    registers::SCTLR_EL2.set(registers::SCTLR_EL2.get() | enda_bit);
    registers::SCTLR_EL1.set(registers::SCTLR_EL1.get() | enda_bit);
}

/// Like `alloc::Box` but with automatic PAuth
#[derive(Debug)]
struct PauthBox<T> {
    ptr: *mut T,
}

impl<T> PauthBox<T> {
    /// # Safety
    /// - do not call this directly; use the macro
    unsafe fn new(mut ptr: *mut T) -> Self {
        unsafe { asm!("PACDZA {}", inout(reg) ptr) }
        Self { ptr }
    }
}

impl<T> ops::Deref for PauthBox<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        let mut ptr = self.ptr;
        unsafe {
            asm!("AUTDZA {}", inout(reg) ptr);
            &*ptr
        }
    }
}

impl<T> ops::DerefMut for PauthBox<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let mut ptr = self.ptr;
        unsafe {
            asm!("AUTDZA {}", inout(reg) ptr);
            &mut *ptr
        }
    }
}

unsafe impl<T> Send for PauthBox<T> {}

exception_handlers!(NoOp);
struct NoOp;
impl ExceptionHandlers for NoOp {}
