//! 03-4 할당기 동작 (`brk` vs `mmap`)
//!
//! Rust의 기본 할당기는 glibc `malloc`을 쓴다. malloc은 커널에서 메모리를 두 방식으로 받는다.
//!   - 작은 할당(기본 128KiB 미만) : 힙을 `brk`로 늘려서 그 안에서 쪼개 준다
//!   - 큰 할당(128KiB 이상)        : 독립된 `mmap` 영역을 만든다. `free`하면 바로 `munmap`되어 반납된다
//! 힙 끝(program break)은 `sbrk(0)`로 볼 수 있다.
//!
//! 확인: `strace -e trace=brk,mmap,munmap ./target/debug/allocator 2>&1 | tail -20`

use memory::*;

fn brk() -> usize {
    // SAFETY: sbrk(0)은 현재 program break를 돌려줄 뿐 아무것도 바꾸지 않는다.
    unsafe { libc::sbrk(0) as usize }
}

fn rss_mib() -> u64 {
    mib(status_kb("VmRSS"))
}

fn main() {
    println!("시작: program break={:#x}  RSS={} MiB", brk(), rss_mib());

    // 1) 작은 할당 1000개(각 1KiB): brk로 힙이 늘어난다
    let b0 = brk();
    let small: Vec<Vec<u8>> = (0..1000).map(|_| vec![1u8; 1024]).collect();
    println!("작은 할당 1000×1KiB: break +{} KiB (brk로 힙 확장)", (brk() - b0) / 1024);

    // 2) 큰 할당: break는 그대로고 mmap 영역이 생긴다
    let b1 = brk();
    let big = vec![1u8; 64 * MIB];
    println!("큰 할당 64MiB      : break +{} KiB  (mmap 영역이라 break는 변하지 않음)  RSS={} MiB", (brk() - b1) / 1024, rss_mib());

    // 3) 큰 할당 해제: munmap으로 곧바로 RSS가 줄어든다
    drop(big);
    println!("큰 할당 해제 후    : RSS={} MiB  (munmap으로 즉시 반납)", rss_mib());

    // 4) 작은 할당 해제: 힙은 그대로 남을 수 있다(조각화, 힙 끝이 비어야 brk를 줄임)
    let b2 = brk();
    drop(small);
    println!("작은 할당 해제 후  : break {} KiB 변화  (힙이 반납되지 않을 수 있다 = 할당기 캐싱)", b2 as i64 / 1024 - brk() as i64 / 1024);
    println!("`strace -e trace=brk,mmap,munmap` 으로 어떤 syscall이 나가는지 확인해 보세요.");
}
