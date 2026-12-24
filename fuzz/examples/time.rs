use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use justjp2_fuzz::{assembled, decode, features};

const SLOW: Duration = Duration::from_secs(1);
const GIVE_UP: Duration = Duration::from_secs(20);
const ROUNDS: usize = 5;
const PAUSE: Duration = Duration::from_secs(15);

struct Timed {
    path: String,
    data: Vec<u8>,
    fastest: Duration,
}

impl Timed {
    fn may_be_sound(&self) -> bool {
        self.fastest > SLOW && self.fastest < GIVE_UP
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let target = args.next();
    let read: fn(Vec<u8>) -> Vec<u8> = match target.as_deref() {
        Some("assembled") => |input| assembled::codestream(&input),
        Some("bytes") => |input| input,
        Some("features") => |input| features::codestream(&input),
        _ => {
            eprintln!("usage: time <assembled|bytes|features> <input>...");
            return ExitCode::from(2);
        }
    };

    let mut inputs = Vec::new();
    for path in args {
        let data = match std::fs::read(&path) {
            Ok(input) => read(input),
            Err(error) => {
                eprintln!("{path}: {error}");
                return ExitCode::from(2);
            }
        };
        let fastest = time_decode(data.clone());
        inputs.push(Timed {
            path,
            data,
            fastest,
        });
    }
    for _ in 1..ROUNDS {
        if !inputs.iter().any(Timed::may_be_sound) {
            break;
        }
        thread::sleep(PAUSE);
        for input in inputs.iter_mut().filter(|input| input.may_be_sound()) {
            input.fastest = input.fastest.min(time_decode(input.data.clone()));
        }
    }

    let mut slow = false;
    for input in &inputs {
        let is_slow = input.fastest > SLOW;
        slow |= is_slow;
        println!(
            "{} {} ms, {} bytes: {}",
            if is_slow { "SLOW" } else { "ok" },
            input.fastest.as_millis(),
            input.data.len(),
            input.path
        );
    }
    ExitCode::from(u8::from(slow))
}

fn time_decode(data: Vec<u8>) -> Duration {
    let (done, finished) = mpsc::channel();
    thread::spawn(move || {
        let start = Instant::now();
        decode(&data);
        let _ = done.send(start.elapsed());
    });
    match finished.recv_timeout(GIVE_UP) {
        Ok(elapsed) => elapsed.min(GIVE_UP),
        Err(mpsc::RecvTimeoutError::Timeout) => GIVE_UP,
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the decode panicked"),
    }
}
