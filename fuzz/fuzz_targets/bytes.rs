#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &[u8]| justjp2_fuzz::decode(input));
