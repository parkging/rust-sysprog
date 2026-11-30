//! 03-7 메모리 압박 실험 (`vm.swappiness`, `vm.vfs_cache_pressure`)
//!
//! 메모리가 부족해지면 커널은 회수한다. 무엇을 먼저 버릴지가 튜닝 포인트다.
//!   - 파일 캐시(깨끗하면 그냥 버림, 더티면 먼저 기록) vs 익명 메모리(스왑으로 내려야 함)
//!   - `vm.swappiness`        : 익명 페이지를 스왑하려는 경향 (0~200, 높을수록 적극적)
//!   - `vm.vfs_cache_pressure`: dentry/inode 캐시를 회수하려는 경향 (기본 100)
//! 이 예제는 익명 메모리를 단계적으로 늘리며 `MemAvailable`, `Cached`, 스왑, 회수 카운터가 어떻게 움직이는지 본다.
//!
//! ⚠ 시스템 전체 메모리를 압박하면 위험하므로, **cgroup 한도를 걸고 실행**하면 그 cgroup 안에서만
//! 회수가 일어나고 호스트에는 영향이 없다. 이 예제는 자기 cgroup의 카운터도 함께 읽어서 보여 준다.
//!   systemd-run --user --scope -p MemoryHigh=256M ./target/debug/memory_pressure 512
//!   (MemoryHigh: 넘으면 즉시 죽이지 않고 회수/스로틀링. MemoryMax는 넘으면 OOM)
//! 인자: 확보할 총 MiB (기본 512). 한도가 없으면 MemAvailable의 절반을 넘는 값은 거부한다.

use memory::*;
use std::thread::sleep;
use std::time::Duration;

/// 현재 프로세스 cgroup(v2) 디렉터리.
fn cgroup_dir() -> Option<String> {
    let cg = std::fs::read_to_string("/proc/self/cgroup").ok()?;
    let rel = cg.lines().find_map(|l| l.strip_prefix("0::"))?.trim().to_string();
    Some(format!("/sys/fs/cgroup{rel}"))
}

/// "key value" 형식 파일(memory.stat, memory.events)에서 값 하나.
fn kv(dir: &str, file: &str, key: &str) -> u64 {
    std::fs::read_to_string(format!("{dir}/{file}")).ok()
        .and_then(|s| s.lines().find_map(|l| { let (k, v) = l.split_once(' ')?; (k == key).then(|| v.parse().ok())? }))
        .unwrap_or(0)
}

fn line(label: &str, cg: &Option<String>) {
    if let Some(d) = cg {
        let cur: u64 = std::fs::read_to_string(format!("{d}/memory.current")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let swap: u64 = std::fs::read_to_string(format!("{d}/memory.swap.current")).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        println!("{label:<10} cgroup: current={:>4} MiB anon={:>4} MiB file={:>3} MiB swap={:>4} MiB | high={:>5} max={:>3} oom={} | pgscan={:>7} pgsteal={:>7}",
            cur >> 20, kv(d, "memory.stat", "anon") >> 20, kv(d, "memory.stat", "file") >> 20, swap >> 20,
            kv(d, "memory.events", "high"), kv(d, "memory.events", "max"), kv(d, "memory.events", "oom_kill"),
            kv(d, "memory.stat", "pgscan"), kv(d, "memory.stat", "pgsteal"));
    } else {
        println!("{label:<10} avail={:>5} MiB cached={:>5} MiB swap_used={:>4} MiB | pgscan_kswapd={:>8} pgscan_direct={:>8} allocstall={:>5}",
            mib(meminfo_kb("MemAvailable")), mib(meminfo_kb("Cached")),
            mib(meminfo_kb("SwapTotal") - meminfo_kb("SwapFree")),
            vmstat("pgscan_kswapd"), vmstat("pgscan_direct"),
            vmstat("allocstall_normal") + vmstat("allocstall_movable"));
    }
}

fn main() {
    let want: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(512);
    let avail = mib(meminfo_kb("MemAvailable")) as usize;
    // 한도 있는 cgroup 안이면 호스트 보호가 되므로 허용한다.
    let cg = cgroup_dir().filter(|d| {
        let m = std::fs::read_to_string(format!("{d}/memory.max")).unwrap_or_default();
        let h = std::fs::read_to_string(format!("{d}/memory.high")).unwrap_or_default();
        m.trim() != "max" || h.trim() != "max"
    });
    if cg.is_none() && want > avail / 2 {
        eprintln!("거부: {want} MiB는 MemAvailable({avail} MiB)의 절반을 넘는다. 더 작은 값을 주거나 cgroup 한도 안에서 실행하세요.");
        std::process::exit(2);
    }
    for k in ["swappiness", "vfs_cache_pressure", "min_free_kbytes"] {
        println!("vm.{k} = {}", std::fs::read_to_string(format!("/proc/sys/vm/{k}")).unwrap_or_default().trim());
    }
    line("시작", &cg);

    let step = 64;
    let mut chunks = Vec::new();
    let mut got = 0;
    while got < want {
        let p = mmap_anon(step * MIB);
        // SAFETY: 방금 mmap 한 영역이다.
        unsafe { touch(p, step * MIB) };
        chunks.push(p);
        got += step;
        line(&format!("+{got}MiB"), &cg);
        sleep(Duration::from_millis(200));
    }
    println!("→ 한도에 닿으면 cgroup의 high/max 이벤트, swap, pgscan/pgsteal(회수)이 늘어난다.");
}
