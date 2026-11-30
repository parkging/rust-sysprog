//! 02-2 `pread`/`pwrite`
//!
//! `read`/`write`는 공유되는 offset을 읽고 갱신한다. 여러 스레드가 같은 fd를 쓰면
//! `lseek`+`read` 사이에 다른 스레드가 끼어들 수 있다(race).
//! `pread`/`pwrite`는 **offset을 인자로 받고 fd의 offset을 건드리지 않는다.**
//! 한 번의 syscall이라 원자적이고, 락 없이 여러 스레드가 같은 fd를 쓸 수 있다.
//! (DB, 로그 서버가 많이 쓰는 방식)
//!
//! Rust에서는 `std::os::unix::fs::FileExt`의 `read_at`/`write_at`이 pread/pwrite다.
//!
//! 확인: `strace -f -e trace=pread64,pwrite64,lseek,read ./target/debug/pread_pwrite`

use file::lab_path;
use std::fs::OpenOptions;
use std::io::Read;
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::thread;

fn main() -> std::io::Result<()> {
    let path = lab_path("pread.bin");
    let f = Arc::new(OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path)?);

    // 8개 레코드(각 16바이트)를 서로 다른 스레드가 자기 위치에 동시에 쓴다. 락 없음.
    let handles: Vec<_> = (0..8u8)
        .map(|i| {
            let f = Arc::clone(&f);
            thread::spawn(move || {
                let rec = [b'A' + i; 16];
                f.write_at(&rec, i as u64 * 16).unwrap(); // pwrite64
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }

    // offset 이동이 없다: 지금 fd의 offset은 여전히 0
    let mut first = [0u8; 4];
    (&*f).read_exact(&mut first)?; // 일반 read: offset 0에서 읽음
    println!("pwrite 후 일반 read의 첫 4바이트 = {:?} (offset은 0에 머물러 있었음)", String::from_utf8_lossy(&first));

    // 임의 위치 읽기: 레코드 5
    let mut rec = [0u8; 16];
    f.read_exact_at(&mut rec, 5 * 16)?; // pread64
    println!("5번 레코드 = {}", String::from_utf8_lossy(&rec));
    Ok(())
}
