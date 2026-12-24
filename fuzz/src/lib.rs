pub mod assembled;
mod choices;
mod codestream;
pub mod features;
mod packets;

use justjp2::budget::Budget;
use justjp2::{j2k, jp2};

const LIMIT: u64 = 4 << 20;

// libFuzzer's timeout handler calls malloc from a signal, and hangs when the
// signal came while the decode held malloc's lock.
#[cfg(fuzzing)]
#[global_allocator]
static ALLOCATOR: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

pub fn decode(data: &[u8]) {
    let mut budget = Budget::new(LIMIT);
    let _ = if data.get(4..8) == Some(b"jP  ") {
        jp2::jp2_decode_with_budget(data, 0, &mut budget)
    } else {
        j2k::j2k_decode_with_budget(data, 0, &mut budget)
    };
    #[cfg(fuzzing)]
    assert_work_is_bounded(data.len() as u64, &budget);
}

#[cfg(fuzzing)]
fn assert_work_is_bounded(input: u64, budget: &Budget) {
    const STEPS_PER_BYTE: u64 = 20;
    const STEPS_PER_INPUT_BIT: u64 = 2;

    let work = budget.work();
    let bound = STEPS_PER_BYTE * (input + budget.used()) + STEPS_PER_INPUT_BIT * 8 * input;
    assert!(
        work <= bound,
        "{work} steps for {input} input bytes and {} charged, {bound} allowed",
        budget.used()
    );
}
