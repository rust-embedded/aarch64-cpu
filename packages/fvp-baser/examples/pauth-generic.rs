//! Pointer Authentication Code using generic key
// runner: FVP_BaseR_AEMv8R -f FVP_BaseR_AEMv8R.cfg
// ignore: aarch64-unknown-none aarch64-unknown-none-softfloat
// rustflags: -Zbranch-protection=pac-ret,leaf
// features: v8-r

#![no_std]
#![no_main]

use core::arch::asm;
use core::cell::UnsafeCell;

use aarch64_cpu::registers::{self, Read as _, Write as _};
use aarch64_pmsa_rt::{ExceptionHandlers, alloc_stack, entry, exception_handlers};
use semihosting::{println, process};

const EXPECTED: [u64; 2] = [0x1111_1111_1111_1111, 0x2222_2222_2222_2222];
const SECRET_KEY: u128 = 0xA82D_2BEC_D289_8BAB_F7C4_ABC1_4796_3340;

entry!(main);

fn main() -> ! {
    // PACGA works out of the box; even with the default key value of `0`
    check_it_works();

    // NOTE needs to be called before any `IntegrityCheckedData::new` call otherwise
    // the stored `pac` will be zero and any following validation will fail
    enable_pauth_generic(SECRET_KEY);
    check_it_works();

    let stack = alloc_stack!(4096).unwrap();
    aarch64_pmsa_rt::drop_exception_level(at_el1, stack)
}

extern "C" fn at_el1() -> ! {
    println!("dropped to EL1");
    check_it_works();

    let checked = IntegrityCheckedData::new(EXPECTED);
    // artificially corrupt the data
    for datum in unsafe { &mut *checked.data.get() } {
        *datum = !*datum;
    }
    let res = checked.peek();
    println!("{res:?}");
    assert!(res.is_err());

    process::exit(0)
}

fn check_it_works() {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    let checked = IntegrityCheckedData::new(EXPECTED);
    let view = checked.peek();
    assert_eq!(EXPECTED, view.unwrap());
    println!("[EL{el}] PAC: {:#0x}", checked.pac);
    assert_ne!(0, checked.pac);
}

fn enable_pauth_generic(key: u128) {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    assert_eq!(2, el, "PAUTH cannot be enabled from EL1 or lower");

    // API: allow PAUTH instructions from EL1
    registers::HCR_EL2.modify(registers::HCR_EL2::API::DisableTrapPointerAuthInstToEl2);

    registers::APGAKEYLO_EL1.set(key as u64);
    registers::APGAKEYHI_EL1.set((key >> 64) as u64);
}

#[derive(Debug)]
struct IntegrityCheckedData<const N: usize> {
    data: UnsafeCell<[u64; N]>,
    pac: u32,
}

impl<const N: usize> IntegrityCheckedData<N> {
    pub fn new(data: [u64; N]) -> Self {
        assert!(N > 1, "`data` must have at least two elements");

        let pac = compute_pac(&data);
        Self {
            data: UnsafeCell::new(data),
            pac,
        }
    }

    pub fn peek(&self) -> Result<&[u64], DataCorruptionError> {
        let new_pac = compute_pac(unsafe { &*self.data.get() });
        println!("PAC is 0x{new_pac:016x}");
        if self.pac == new_pac {
            Ok(unsafe { &*self.data.get() })
        } else {
            Err(DataCorruptionError {
                expected: self.pac,
                got: new_pac,
            })
        }
    }
}

#[derive(Debug)]
#[allow(dead_code)]
struct DataCorruptionError {
    expected: u32,
    got: u32,
}

fn compute_pac(data: &[u64]) -> u32 {
    let mut data = data.iter().copied();
    let mut out = data.next().unwrap();
    for datum in data {
        unsafe { asm!("PACGA {0}, {0}, {1}", inout(reg) out, in(reg) datum) }
    }
    (out >> 32) as u32
}

exception_handlers!(NoOp);
struct NoOp;
impl ExceptionHandlers for NoOp {}
