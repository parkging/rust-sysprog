//! 03-1 `/proc/self/smaps`, `status`, `maps` 파서
//!
//! 프로세스의 메모리 사용량에는 여러 "크기"가 있다.
//!   - VSZ (VmSize) : 예약한 **가상 주소 공간** 전체. 실제 메모리와 무관하게 커질 수 있다
//!   - RSS (VmRSS)  : 지금 **물리 메모리에 올라와 있는** 페이지 합 (공유 페이지도 전부 포함)
//!   - PSS          : 공유 페이지를 공유한 프로세스 수로 나눈 값. 합산이 의미 있는 지표
//!   - Private/Shared + Clean/Dirty : 누가 쓰는가, 디스크와 같은가
//! 이 예제는 `mmap`만 한 상태와 실제로 쓴 상태에서 이 값들이 어떻게 달라지는지 보여 준다.
//!
//! 확인: `cat /proc/<pid>/smaps_rollup`, `pmap -x <pid>`

use memory::*;

fn snapshot(label: &str) {
    let r = smaps_rollup("self");
    println!(
        "{label:<22} VSZ={:>6} MiB  RSS={:>5} MiB  PSS={:>5} MiB  Private_Dirty={:>5} MiB",
        mib(status_kb("VmSize")), mib(status_kb("VmRSS")),
        mib(*r.get("Pss").unwrap_or(&0)), mib(*r.get("Private_Dirty").unwrap_or(&0)),
    );
}

/// `/proc/self/maps` 한 줄: 주소범위 권한 offset dev inode 경로
fn top_mappings(n: usize) {
    let s = std::fs::read_to_string("/proc/self/maps").unwrap();
    println!("--- /proc/self/maps 일부 ({}개 중 {n}개) ---", s.lines().count());
    for l in s.lines().filter(|l| l.contains("[heap]") || l.contains("[stack]") || l.contains("[vdso]") || l.contains("smaps_parser")).take(n) {
        println!("{l}");
    }
}

fn main() {
    snapshot("시작");

    let len = 256 * MIB;
    let p = mmap_anon(len);
    snapshot("mmap 256MiB 직후");
    println!("  → VSZ만 늘고 RSS는 그대로: 주소 공간만 예약했고 물리 메모리는 아직 없다");

    // SAFETY: 방금 mmap 한 len 바이트의 쓰기 가능한 영역이다.
    unsafe { touch(p, len / 2) };
    snapshot("절반(128MiB) 쓴 뒤");
    println!("  → 쓴 페이지만 RSS/Private_Dirty로 올라옴 (demand paging)");

    // SAFETY: 위와 같다.
    unsafe { touch(p, len) };
    snapshot("전부 쓴 뒤");

    top_mappings(6);
}
