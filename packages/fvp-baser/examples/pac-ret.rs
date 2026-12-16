//! Pointer Authentication for branch protection
// runner: FVP_BaseR_AEMv8R -f FVP_BaseR_AEMv8R.cfg
// ignore: aarch64-unknown-none aarch64-unknown-none-softfloat
// rustflags: -Zbranch-protection=pac-ret,leaf
// features: v8-r

#![no_std]
#![no_main]

use core::arch::{asm, naked_asm};

use aarch64_cpu::registers::{self, Read as _, Write as _};
use aarch64_pmsa_rt::{ExceptionHandlers, alloc_stack, entry, exception_handlers};
use semihosting::{eprintln, println, process};

entry!(main);

const VA_BITS: usize = 48; // assuming no FEAT_VLA
const SECRET_KEY: u128 = 0xA82D_2BEC_D289_8BAB_F7C4_ABC1_4796_3340;
const PAUTH_POISON: u64 = 0x2000; // for key A

fn main() -> ! {
    expect_unsigned_lr();

    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    assert_eq!(2, el, "this program must run at EL2");

    enable_branch_protection_and_continue(SECRET_KEY, el2_with_pauth_enabled);
}

extern "C" fn el2_with_pauth_enabled() -> ! {
    expect_signed_lr();

    let stack = alloc_stack!(4096).unwrap();
    aarch64_pmsa_rt::drop_exception_level(at_el1, stack);
}

extern "C" fn at_el1() -> ! {
    expect_signed_lr();

    force_fault();
    unreachable!()
}

pub fn enable_branch_protection_and_continue(key: u128, f: extern "C" fn() -> !) -> ! {
    // APK: allow access to APIAKEY*_EL1 from EL1; and
    // API: allow PAUTH instructions from EL1
    registers::HCR_EL2.modify(
        registers::HCR_EL2::APK::DisableTrapPointerAuthKeyRegsToEl2
            + registers::HCR_EL2::API::DisableTrapPointerAuthInstToEl2,
    );

    registers::APIAKEYLO_EL1.set(key as u64);
    registers::APIAKEYHI_EL1.set((key >> 64) as u64);

    enable_pauth_key_a_and_continue(f)
}

// registers::SCTLR_EL2.modify(registers::SCTLR_EL2::ENIA::Enabled);
// registers::SCTLR_EL1.modify(registers::SCTLR_EL1::ENIA::Enabled);
#[unsafe(naked)]
extern "C" fn enable_pauth_key_a_and_continue(f: extern "C" fn() -> !) -> ! {
    naked_asm!(
        "
mrs x8, SCTLR_EL2
orr x8, x8, #0x80000000
msr SCTLR_EL2, x8

mrs x8, SCTLR_EL1
orr x8, x8, #0x80000000
msr SCTLR_EL1, x8

isb
blr x0
",
    )
}

#[inline(never)]
fn force_fault() {
    // this clears the PAC code from the X30 register and makes a subsequent `retaa` fail
    unsafe { asm!("xpaci x30") }
}

#[inline(never)]
fn expect_unsigned_lr() {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    let (lr, pac) = read_lr_and_pac();
    assert_eq!(0, pac);
    println!("[EL{el}] PAC is Zero");
    eprintln!("[EL{el}] UNsigned LR: {lr:#x}");
}

#[inline(never)]
fn expect_signed_lr() {
    let el = registers::CurrentEL.read(registers::CurrentEL::EL);
    let (lr, pac) = read_lr_and_pac();
    assert_ne!(0, pac);
    println!("[EL{el}] PAC is Non-Zero");
    eprintln!("[EL{el}]   SIGNED LR: {lr:#x}");
}

#[inline(always)]
fn read_lr_and_pac() -> (u64, u64) {
    let lr = registers::LR.get();
    let pac = extract_pac(lr);
    (lr, pac)
}

fn extract_pac(lr: u64) -> u64 {
    lr >> VA_BITS
}

exception_handlers!(MyExceptionHandlers);
struct MyExceptionHandlers;
impl ExceptionHandlers for MyExceptionHandlers {
    extern "C" fn sync_current(_context: &aarch64_pmsa_rt::StackedRegisters) {
        println!("reached SYNC exception, as expected");

        let el = registers::CurrentEL.read(registers::CurrentEL::EL);
        assert_eq!(1, el, "expected EL1; found EL{el}");

        // when FEAT_FPAC is absent the PAuth failure poisons the address value and that
        // then produces an instruction abort error.
        let ec = registers::ESR_EL1.read_as_enum(registers::ESR_EL1::EC);
        assert_eq!(
            Some(registers::ESR_EL1::EC::Value::InstrAbortCurrentEL),
            ec,
            "wrong error class reported"
        );

        let faulty_addr = registers::FAR_EL1.get();
        let pac = extract_pac(faulty_addr);
        assert_eq!(
            PAUTH_POISON, pac,
            "missing or unexpected poison bit pattern in Fault Address Register"
        );

        println!("Exception state looks good! Exiting...");

        process::exit(0)
    }
}
