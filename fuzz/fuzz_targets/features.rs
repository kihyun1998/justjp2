#![no_main]

use justjp2_fuzz::{decode, features};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|choices: &[u8]| decode(&features::codestream(choices)));
