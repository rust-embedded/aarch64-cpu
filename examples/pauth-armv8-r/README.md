# Examples for Armv8-R AArch64 systems with Pointer Authentication

This folder contains example programs for the Armv8-R AArch64 architecture that
show how to use Pointer Authentication.

These live in a different folder to the normal Armv8-R examples because they
require additional compiler flags, and a nightly Rust toolchain release.

## Dependencies

* Arm's Fixed Virtual Platform (FVP) Architecture Envelope Model (AEM) Base R,
  AKA `FVP_BaseR_AEMv8R` [1]

  The FVP is used to execute the examples. Ensure that it's part of your
  `$PATH`. Version 'Fast Models [11.31.28 (Mar  1 2026)]' has been tested.

* A Rust toolchain that supports the `aarch64v8r-unknown-none` compilation target.

  At the time of writing that target is not yet available on stable so `nightly-2026-11-24` is
  specified in `rust-toolchain.toml`. Cargo has been configured to build `libcore` from source,
  because this is a Tier 3 target and so not available through `rustup`.

[1]: https://developer.arm.com/Tools%20and%20Software/Fixed%20Virtual%20Platforms/Arm%20Architecture%20FVPs

## Running the examples

All commands in this section are meant to be executed using this directory as the working directory.

### `pac-ret`

Shows how to enable Pointer Authentication for Branch Protection. This signs the LR
register on entry to a function, and ensures the LR value is unmodified on exit from
the function (protecting it from malicious changes that might cause the function to
return to somewhere unexpected).

```console
$ cargo run --bin pac-ret
   Compiling examples v0.0.0 (./examples)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.14s
     Running `FVP_BaseR_AEMv8R -f fvp_cfg.txt target/aarch64v8r-unknown-none/debug/pac-ret`
[EL2] PAC is Zero
[EL2] UNsigned LR: 0x20d4
[EL2] PAC is Non-Zero
[EL2]   SIGNED LR: 0xe56bc90000001f50
[EL1] PAC is Non-Zero
[EL1]   SIGNED LR: 0x4768b30000001f50
reached SYNC exception, as expected
Exception state looks good! Exiting...
```

### `pauth-data`

Shows how to use the Pointer Authentication instructions to validate that a pointer
has not been modified before allowing access through the pointer with `Deref`.

```console
$ cargo run --bin pauth-data
   Compiling examples v0.0.0 (./examples)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.10s
     Running `FVP_BaseR_AEMv8R -f fvp_cfg.txt target/aarch64v8r-unknown-none/debug/pauth-data`
[EL2] pauthed_ptr=PauthBox { ptr: 0x15e40 }
[EL2] peeled_ptr=0x15e40
[EL2] data=43
dropped to EL1
[EL1] pauthed_ptr=PauthBox { ptr: 0x15e50 }
[EL1] peeled_ptr=0x15e50
[EL1] data=25

Info: /OSCI/SystemC: Simulation stopped by user.
```

### `pauth-generic`

Shows how to use the Pointer Authentication instructions to checksum any 64-bit values.

```console
$ cargo run --bin pauth-generic
   Compiling examples v0.0.0 (./examples)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.03s
     Running `FVP_BaseR_AEMv8R -f fvp_cfg.txt target/aarch64v8r-unknown-none/debug/pauth-generic`
[EL2] PAC: 0x2506e0cc
[EL2] PAC: 0xb7c2375
dropped to EL1
[EL1] PAC: 0xb7c2375
Err(DataCorruptionError { expected: 192684917, got: 3429284809 })

Info: /OSCI/SystemC: Simulation stopped by user.
```

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](../../LICENSE-APACHE) or
  http://www.apache.org/licenses/LICENSE-2.0)
- MIT License ([LICENSE-MIT](../../LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the
work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any
additional terms or conditions.

## Code of Conduct

Contribution to this crate is organized under the terms of the [Rust Code of
Conduct][CoC], the maintainer of this crate, the [Embedded Devices Working
Group's Arm Team][team], promises to intervene to uphold that code of conduct.

[CoC]: CODE_OF_CONDUCT.md
[team]: https://github.com/rust-embedded/wg#the-arm-team
