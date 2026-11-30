//! 03.5-2 LRU와 핫 데이터 보호 관찰
//!
//! 메모리가 부족하면 커널은 파일 캐시에서 "덜 쓰는" 페이지부터 회수한다. 큰 파일을 한 번 훑는 스캔이
//! 자주 쓰는 핫 데이터를 쓸어내지 않는지가 관건이다.
//!
//! 전통적인 설명(2-list LRU): 한 번 읽힌 페이지는 `Inactive(file)`, 다시 접근되면 `Active(file)`로 승격되고,
//! 회수는 inactive 끝부터 한다.
//! **이 머신의 커널은 MGLRU(multi-gen LRU)를 쓴다** (`/sys/kernel/mm/lru_gen/enabled`). MGLRU는 페이지를
//! 세대(generation)로 나누고, `meminfo`의 Active/Inactive는 세대에서 유도한 근사값이다.
//! 그래서 "두 번 읽으면 승격되어 안전하다"는 단순한 기대는 맞지 않는다. 직접 실험으로 확인한다.
//!
//! 실험 1: 핫 파일을 두 번 읽은 뒤, 큰 파일을 한 번 스캔한다. 핫 파일은 살아남는가?
//! 실험 2: 스캔하는 **도중에도** 핫 파일을 계속 읽는다(실제 서비스처럼). 이번에는 살아남는가?
//!
//! 메모리가 넉넉하면 회수가 일어나지 않아 차이가 안 보인다. **cgroup 한도 안에서 실행**해야 뚜렷하다.
//!   systemd-run --user --scope -p MemoryHigh=300M ./target/debug/lru_observe
//! 인자: [핫 파일 MiB=128] [스캔 파일 MiB=768]

use file::{bar, evict, make_file, resident_pages};
use memory::*;
use std::fs::File;
use std::io::Read;

fn read_all(f: &mut File) {
    let mut buf = vec![0u8; MIB];
    while f.read(&mut buf).unwrap() > 0 {}
}

fn lru(label: &str) {
    println!("{label:<24} Active(file)={:>5} MiB  Inactive(file)={:>5} MiB", mib(meminfo_kb("Active(file)")), mib(meminfo_kb("Inactive(file)")));
}

fn hot_state(hot: &File, label: &str) {
    let (r, t) = resident_pages(hot).unwrap();
    println!("  {label:<28} 핫 파일 상주 {}", bar(r, t));
}

/// 스캔 파일을 `chunk` MiB씩 읽는다. `interleave`면 조각마다 핫 파일을 한 번씩 읽는다.
fn scan_with(scan: &mut File, hot: &mut File, scan_mb: usize, interleave: bool) {
    use std::io::Seek;
    let mut buf = vec![0u8; MIB];
    let chunk = 32;
    for _ in 0..scan_mb / chunk {
        for _ in 0..chunk {
            if scan.read(&mut buf).unwrap() == 0 {
                break;
            }
        }
        if interleave {
            hot.rewind().unwrap();
            read_all(hot);
        }
    }
}

fn main() -> std::io::Result<()> {
    use std::io::Seek;
    let hot_mb: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(128);
    let scan_mb: usize = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(768);
    let hot_path = make_file("lru_hot.bin", hot_mb * MIB)?;
    let scan_path = make_file("lru_scan.bin", scan_mb * MIB)?;
    let mut hot = File::open(&hot_path)?;
    let mut scan = File::open(&scan_path)?;
    println!("MGLRU = {}", std::fs::read_to_string("/sys/kernel/mm/lru_gen/enabled").unwrap_or("없음".into()).trim());

    for (name, interleave) in [("실험 1: 핫 2회 읽기 → 스캔", false), ("실험 2: 스캔 도중 핫 계속 읽기", true)] {
        println!("--- {name}");
        evict(&hot)?;
        evict(&scan)?;
        scan.rewind()?;
        hot.rewind()?;
        read_all(&mut hot);
        hot.rewind()?;
        read_all(&mut hot);
        lru("핫 파일 2회 읽은 직후");
        hot_state(&hot, "스캔 전");
        scan_with(&mut scan, &mut hot, scan_mb, interleave);
        lru(&format!("스캔 {scan_mb}MiB 후"));
        hot_state(&hot, "스캔 후");
        let (r, t) = resident_pages(&scan)?;
        println!("  {:<28} 스캔 파일 상주 {}", "", bar(r, t));
    }
    Ok(())
}
