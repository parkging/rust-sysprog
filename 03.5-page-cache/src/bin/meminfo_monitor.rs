//! 03.5-1 `/proc/meminfo`, `/proc/vmstat` 모니터
//!
//! "이 시스템의 메모리는 어디에 쓰이고 있나?"를 한 화면으로 보는 도구.
//!   - MemFree       : 정말 아무도 안 쓰는 메모리 (작아도 정상. 리눅스는 남는 메모리를 캐시로 쓴다)
//!   - MemAvailable  : 회수 가능한 캐시까지 합친 **실제 쓸 수 있는 양** (이 값을 봐야 한다)
//!   - Cached/Buffers: 페이지 캐시 / 블록 디바이스 버퍼
//!   - Active(file)/Inactive(file): 파일 캐시 LRU 두 리스트
//!   - Dirty/Writeback: 디스크에 아직 안 내려간 / 내려가는 중인 페이지
//!   - Mapped        : 프로세스가 mmap 으로 매핑해 쓰는 캐시
//! `/proc/vmstat`의 누적 카운터는 **차이(초당 변화량)** 로 봐야 의미가 있다.
//!
//! 사용법: `meminfo_monitor [횟수=10] [간격초=1]`

use memory::*;
use std::thread::sleep;
use std::time::Duration;

const KEYS: [&str; 6] = ["pgpgin", "pgpgout", "pgfault", "pgmajfault", "pswpin", "pswpout"];

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(10);
    let sec: u64 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    println!("{:>4} {:>7} {:>7} {:>7} {:>7} {:>8} {:>8} {:>6} {:>6} {:>6} | {:>8} {:>8} {:>8} {:>8} {:>6} {:>6}",
        "t", "avail", "free", "cached", "buffers", "act_file", "inact_f", "dirty", "wback", "mapped",
        "pgin/s", "pgout/s", "fault/s", "major/s", "swin/s", "swout/s");
    let mut prev: Vec<u64> = KEYS.iter().map(|k| vmstat(k)).collect();
    for t in 0..n {
        sleep(Duration::from_secs(sec));
        let cur: Vec<u64> = KEYS.iter().map(|k| vmstat(k)).collect();
        let d: Vec<u64> = cur.iter().zip(&prev).map(|(c, p)| (c - p) / sec).collect();
        println!("{:>4} {:>7} {:>7} {:>7} {:>7} {:>8} {:>8} {:>6} {:>6} {:>6} | {:>8} {:>8} {:>8} {:>8} {:>6} {:>6}",
            t + 1,
            mib(meminfo_kb("MemAvailable")), mib(meminfo_kb("MemFree")), mib(meminfo_kb("Cached")), mib(meminfo_kb("Buffers")),
            mib(meminfo_kb("Active(file)")), mib(meminfo_kb("Inactive(file)")),
            mib(meminfo_kb("Dirty")), mib(meminfo_kb("Writeback")), mib(meminfo_kb("Mapped")),
            d[0], d[1], d[2], d[3], d[4], d[5]);
        prev = cur;
    }
    println!("(메모리 열은 MiB, pgin/pgout은 KiB/s, fault/swap 열은 횟수 또는 페이지/s)");
}
