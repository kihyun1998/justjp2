mod common;

use std::panic::{self, AssertUnwindSafe};

use common::{fixture, fixtures_dir};

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let mut found: Vec<(String, Vec<u8>)> = std::fs::read_dir(fixtures_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".j2k") || name.ends_with(".jp2"))
        .map(|name| {
            let data = fixture(&name);
            (name, data)
        })
        .collect();
    found.sort();
    assert!(found.len() >= 30, "{} fixtures found", found.len());
    found
}

fn header_len(data: &[u8]) -> usize {
    data.windows(2)
        .position(|w| w == [0xFF, 0x93])
        .map_or(data.len(), |sod| sod + 2)
}

fn variants(data: &[u8]) -> Vec<(String, Vec<u8>)> {
    let header = header_len(data);
    let mut out = Vec::new();
    for len in (0..data.len()).filter(|&len| len <= header + 16 || len % 29 == 0) {
        out.push((format!("cut at {len}"), data[..len].to_vec()));
    }
    for at in 0..data.len() {
        let values: &[u8] = match at {
            _ if at < header => &[0x00, 0x04, 0xFF, data[at] ^ 0x80],
            _ if at % 31 == 0 => &[data[at] ^ 0x80],
            _ => &[],
        };
        for &value in values.iter().filter(|&&v| v != data[at]) {
            let mut patched = data.to_vec();
            patched[at] = value;
            out.push((format!("byte {at} set to 0x{value:02X}"), patched));
        }
    }
    out
}

#[test]
fn truncated_and_corrupted_fixtures_never_panic() {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let fixtures = fixtures();
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let results: Vec<(usize, Vec<String>)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let fixtures = &fixtures;
                scope.spawn(move || {
                    let mut count = 0;
                    let mut panics = Vec::new();
                    for (name, data) in fixtures {
                        for (what, variant) in variants(data).into_iter().skip(t).step_by(threads) {
                            count += 1;
                            let decoded =
                                panic::catch_unwind(AssertUnwindSafe(|| justjp2::decode(&variant)));
                            if decoded.is_err() {
                                panics.push(format!("{name}: {what}"));
                            }
                        }
                    }
                    (count, panics)
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    panic::set_hook(hook);
    let count: usize = results.iter().map(|(n, _)| n).sum();
    let panics: Vec<&String> = results.iter().flat_map(|(_, p)| p).collect();
    assert!(
        panics.is_empty(),
        "{} of {count} variants panicked, among them:\n{}",
        panics.len(),
        panics[..panics.len().min(20)]
            .iter()
            .map(|p| p.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
}
