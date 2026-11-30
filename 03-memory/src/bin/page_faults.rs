//! 03-3 demand paging과 페이지 폴트 카운트
//!
//! `mmap`/`malloc`은 주소 공간만 예약한다. 물리 페이지는 **처음 접근할 때** 페이지 폴트로 할당된다.
//!   - minor fault : 디스크 I/O 없이 처리 (익명 페이지에 0 페이지 할당, 이미 캐시에 있는 파일 페이지 매핑)
//!   - major fault : 디스크에서 읽어 와야 함 (캐시에 없는 파일 페이지, 스왑 인)
//! 폴트 하나는 수백 ns~수 µs이고, 메모리를 많이 쓰는 프로그램은 폴트 비용이 눈에 띈다.
//!
//! 확인: `perf stat -e page-faults,minor-faults,major-faults ./target/debug/page_faults`
//!       `/usr/bin/time -v ./target/debug/page_faults` 의 Minor/Major page faults

use memory::*;
use std::fs::File;
use std::os::fd::AsRawFd;
use std::time::Instant;

fn main() -> std::io::Result<()> {
    // 1) 익명 메모리: 첫 접근마다 minor fault
    let len = 256 * MIB;
    let p = mmap_anon(len);
    let (min0, maj0) = faults();
    let t = Instant::now();
    // SAFETY: 방금 mmap 한 영역이다.
    unsafe { touch(p, len) };
    let dt = t.elapsed();
    let (min1, maj1) = faults();
    let pages = len / PAGE;
    println!("익명 256MiB 첫 접근: minor +{} (페이지 {pages}개), major +{}, {:.1} ms → 폴트당 약 {:.2} µs",
        min1 - min0, maj1 - maj0, dt.as_secs_f64() * 1e3, dt.as_secs_f64() * 1e6 / pages as f64);

    // 같은 영역을 다시 접근: 이미 매핑돼 있어 폴트 없음
    let t = Instant::now();
    // SAFETY: 같은 영역이다.
    unsafe { touch(p, len) };
    let (min2, _) = faults();
    println!("다시 접근           : minor +{}, {:.1} ms (이미 매핑됨)", min2 - min1, t.elapsed().as_secs_f64() * 1e3);

    // 2) 파일 매핑: 캐시에 없으면 major fault
    let path = std::env::temp_dir().join("page_faults.bin");
    let path = if path.starts_with("/tmp") { std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/pf.bin") } else { path };
    std::fs::write(&path, vec![7u8; 64 * MIB])?;
    let f = File::open(&path)?;
    f.sync_all()?;
    // SAFETY: 유효한 fd. 깨끗한 페이지를 캐시에서 버려 major fault를 유도한다.
    unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    // SAFETY: 읽기 전용 파일 매핑.
    let m = unsafe { libc::mmap(std::ptr::null_mut(), 64 * MIB, libc::PROT_READ, libc::MAP_PRIVATE, f.as_raw_fd(), 0) } as *const u8;
    let (a_min, a_maj) = faults();
    let t = Instant::now();
    let mut sum = 0u64;
    for i in (0..64 * MIB).step_by(PAGE) {
        // SAFETY: 매핑 범위 안이다.
        sum += unsafe { m.add(i).read_volatile() } as u64;
    }
    let (b_min, b_maj) = faults();
    println!("파일 64MiB 첫 접근  : minor +{}, major +{}, {:.1} ms (checksum {sum})",
        b_min - a_min, b_maj - a_maj, t.elapsed().as_secs_f64() * 1e3);
    println!("  → major는 readahead 덕에 페이지 수보다 훨씬 적다. 한 번의 폴트로 여러 페이지가 올라온다.");
    std::fs::remove_file(path).ok();
    Ok(())
}
