use std::io::Read;
use std::time::Instant;
fn main() {
    let p = std::path::Path::new("data/in.txt");
    let n = 10_000u32;
    let t = Instant::now();
    for _ in 0..n { let _ = std::fs::canonicalize(p).unwrap(); }
    let canon = t.elapsed() / n;
    let t = Instant::now();
    let mut total = 0usize;
    for _ in 0..n { let mut s = String::new(); std::fs::File::open(p).unwrap().read_to_string(&mut s).unwrap(); total += s.len(); }
    let read = t.elapsed() / n;
    let t = Instant::now();
    for _ in 0..n { let c = std::fs::canonicalize(p).unwrap(); let mut s = String::new(); std::fs::File::open(&c).unwrap().read_to_string(&mut s).unwrap(); total += s.len(); }
    let both = t.elapsed() / n;
    let t = Instant::now();
    for _ in 0..n { let _ = std::fs::canonicalize(p).unwrap(); let c = std::fs::canonicalize(p).unwrap(); let mut s = String::new(); std::fs::File::open(&c).unwrap().read_to_string(&mut s).unwrap(); total += s.len(); }
    let two = t.elapsed() / n;
    println!("per call: canonicalize {:?} | open+read {:?} | canonicalize+open+read {:?} | 2x canonicalize+open+read {:?} ({} bytes)", canon, read, both, two, total);
}
