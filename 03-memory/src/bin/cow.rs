//! 03-6 COW(copy-on-write) 실험
//!
//! `fork` 직후 부모와 자식은 **같은 물리 페이지를 읽기 전용으로 공유**한다. 한쪽이 쓰는 순간
//! 페이지 폴트가 나고 커널이 그 페이지만 복제해 쓰는 쪽에 준다.
//! `smaps_rollup`의 항목으로 본다.
//!   - fork 직후 자식: Rss는 부모와 같지만 `Shared_Dirty`/`Pss`로 나뉘어 계산되고 Private는 거의 0
//!   - 자식이 절반을 쓴 뒤: 쓴 만큼 `Private_Dirty`로 이동 (물리 메모리 실제 증가)
//!
//! 확인: `strace -f -e trace=clone,clone3 ./target/debug/cow`, `free -m` 비교

use memory::*;
use std::time::Instant;

fn show(who: &str, pid: impl std::fmt::Display) {
    let r = smaps_rollup(pid);
    let g = |k: &str| mib(*r.get(k).unwrap_or(&0));
    println!("{who:<18} Rss={:>4} MiB  Pss={:>4} MiB  Shared_Dirty={:>4} MiB  Private_Dirty={:>4} MiB",
        g("Rss"), g("Pss"), g("Shared_Dirty"), g("Private_Dirty"));
}

fn main() {
    let len = 256 * MIB;
    let p = mmap_anon(len);
    // SAFETY: 방금 mmap 한 영역이다.
    unsafe { touch(p, len) };
    show("fork 전 부모", "self");

    // SAFETY: 단일 스레드 프로그램이다.
    match unsafe { libc::fork() } {
        0 => {
            show("fork 직후 자식", "self");
            let t = Instant::now();
            // SAFETY: 자식 주소공간 안의 같은 영역이다.
            unsafe { touch(p, len / 2) }; // 절반에 쓴다 → 페이지마다 COW 폴트
            println!("자식이 128MiB 쓰는 데 {:.1} ms (COW 복제 포함)", t.elapsed().as_secs_f64() * 1e3);
            show("자식 쓴 뒤", "self");
            std::process::exit(0);
        }
        child => {
            let mut st = 0;
            // SAFETY: 방금 만든 자식을 기다린다.
            unsafe { libc::waitpid(child, &mut st, 0) };
            show("자식 종료 후 부모", "self");
        }
    }
}
