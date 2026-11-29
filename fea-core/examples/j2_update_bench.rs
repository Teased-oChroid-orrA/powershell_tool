//! Micro-benchmark and bit-identity checksum of the finite-strain J2 point update (issue #383, `docs/issue-383-phase-15.md`).
//!
//! `cargo run --release -p fea-core --example j2_update_bench`: times `finite_strain_update` on a fixed pseudo-random set of
//! deformation gradients (elastic, plastic from a virgin state, plastic from a yielded state, repeated eigenvalues) and prints
//! ns per call plus an XOR/rotate checksum of every output bit, so a refactor can be checked for bit-identical results.
use fea_core::material::{finite_strain_update, Moduli};
use mechanics_core::hardening::Hardening;
use std::hint::black_box;

#[cfg(all(unix, target_pointer_width = "64"))]
#[repr(C)]
struct Timespec {
    sec: i64,
    nsec: i64,
}

#[cfg(all(unix, target_pointer_width = "64"))]
extern "C" {
    fn clock_gettime(clk: u32, tp: *mut Timespec) -> i32;
}

/// CPU time of this thread in seconds: unlike wall time it does not grow when other processes share the machine.
#[cfg(all(unix, target_pointer_width = "64"))]
fn thread_cpu_seconds() -> f64 {
    #[cfg(target_os = "macos")]
    const CLOCK_THREAD_CPUTIME_ID: u32 = 16;
    #[cfg(not(target_os = "macos"))]
    const CLOCK_THREAD_CPUTIME_ID: u32 = 3;
    let mut t = Timespec { sec: 0, nsec: 0 };
    // SAFETY: `t` is a valid out-pointer for the C `timespec` of 64-bit Darwin and Linux.
    unsafe { clock_gettime(CLOCK_THREAD_CPUTIME_ID, &mut t) };
    t.sec as f64 + t.nsec as f64 * 1e-9
}

/// Other platforms (Windows): wall time since the first call. Only a shared machine makes it noisier than thread CPU time.
#[cfg(not(all(unix, target_pointer_width = "64")))]
fn thread_cpu_seconds() -> f64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

fn main() {
    let mo = Moduli::new(10.0e6, 0.33);
    let law = Hardening::linear(20_000.0, 1.0, 1.0).unwrap();
    let mut seed = 0x9E3779B97F4A7C15u64;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    let virgin = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
    // (label, amplitude of the displacement gradient, yielded history)
    let yielded = finite_strain_update(
        mo,
        &law,
        &[[1.03, 0.2, 0.0], [0.0, 0.97, 0.0], [0.0, 0.0, 1.0]],
        &virgin,
    )
    .unwrap()
    .state;
    let cases: [(&str, f64, [f64; 7]); 4] = [
        ("elastic", 1.0e-3, virgin),
        ("plastic (virgin)", 0.05, virgin),
        ("plastic (yielded history)", 0.05, yielded),
        ("elastic, tiny", 1.0e-7, virgin),
    ];
    let n = 100_000usize;
    // `J2_DUMP=file`: write every output of the first 1,024 calls per case (f64 bits, little endian) for a differential comparison.
    let mut dump: Vec<u8> = Vec::new();
    let mut fdump: Vec<u8> = Vec::new();
    let want_dump = std::env::var_os("J2_DUMP").is_some();
    let mut checksum = 0u64;
    for (label, amp, old) in cases {
        let fs: Vec<[[f64; 3]; 3]> = (0..1024)
            .map(|_| {
                std::array::from_fn(|i| {
                    std::array::from_fn(|j| amp * 2.0 * rnd() + if i == j { 1.0 } else { 0.0 })
                })
            })
            .collect();
        for f in fs.iter().flatten().flatten() {
            fdump.extend_from_slice(&f.to_le_bytes());
        }
        // Best of five timed passes: other processes share the machine, the minimum is the least disturbed.
        let (mut best, mut acc) = (f64::INFINITY, 0u64);
        for _ in 0..5 {
            let t = thread_cpu_seconds();
            acc = 0;
            for k in 0..n {
                let up = finite_strain_update(mo, &law, black_box(&fs[k & 1023]), black_box(&old))
                    .unwrap();
                if want_dump && k < 1024 {
                    for v in up
                        .stress
                        .iter()
                        .flatten()
                        .chain(up.tangent.iter().flatten())
                        .chain(up.state.iter())
                    {
                        dump.extend_from_slice(&v.to_le_bytes());
                    }
                }
                for v in up
                    .stress
                    .iter()
                    .flatten()
                    .chain(up.tangent.iter().flatten())
                    .chain(up.state.iter())
                {
                    acc = acc.rotate_left(5) ^ v.to_bits();
                }
            }
            best = best.min((thread_cpu_seconds() - t) * 1e9 / n as f64);
            if want_dump {
                break;
            }
        }
        let ns = best;
        println!("{label:28} {ns:8.1} ns/call   checksum {acc:016x}");
        checksum ^= acc;
    }
    println!("total checksum {checksum:016x}");
    if let Some(path) = std::env::var_os("J2_DUMP") {
        std::fs::write(&path, dump).unwrap();
        std::fs::write(std::path::Path::new(&path).with_extension("f"), fdump).unwrap();
    }
}
