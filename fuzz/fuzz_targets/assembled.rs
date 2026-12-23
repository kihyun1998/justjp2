#![no_main]

use justjp2_fuzz::{assembled, decode};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|choices: &[u8]| decode(&assembled::codestream(choices)));
