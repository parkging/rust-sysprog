//! 02-3 버퍼드 vs 언버퍼드 I/O, syscall 횟수 비교
//!
//! syscall은 유저↔커널 전환 비용이 든다. 1바이트씩 `write`하면 syscall이 1바이트마다 나가고,
//! `BufWriter`는 유저 공간 버퍼(기본 8KiB)에 모았다가 한 번에 `write`한다.
//!
//! 확인: `strace -c -e trace=write ./target/debug/buffered_io`  (write 호출 횟수 비교)

use file::{lab_path, timed};
use std::fs::File;
use std::io::{BufWriter, Write};

const N: usize = 200_000;

fn main() -> std::io::Result<()> {
    let a = lab_path("unbuffered.txt");
    let b = lab_path("buffered.txt");

    timed(&format!("언버퍼드 {N}회 write(1바이트)"), || -> std::io::Result<()> {
        let mut f = File::create(&a)?; // File은 버퍼가 없다: write 한 번 = syscall 한 번
        for _ in 0..N {
            f.write_all(b"x")?;
        }
        Ok(())
    })?;

    timed(&format!("BufWriter {N}회 write(1바이트)"), || -> std::io::Result<()> {
        let mut w = BufWriter::new(File::create(&b)?); // 8KiB 모이면 write 1회
        for _ in 0..N {
            w.write_all(b"x")?;
        }
        w.flush()
    })?;

    println!("예상 syscall 수: 언버퍼드 {N}회, BufWriter 약 {}회", N.div_ceil(8192));
    println!("`strace -c -e trace=write` 로 실제 횟수를 확인해 보세요.");
    Ok(())
}
