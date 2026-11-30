//! 03-8 보조: cgroup 한도 안에서 일부러 OOM을 일으키는 프로그램
//!
//! **안전장치**: 자기 cgroup에 메모리 한도(`memory.max`)가 없으면 실행을 거부한다.
//! 한도가 없으면 시스템 전체 OOM이 일어날 수 있기 때문이다.
//!
//! 실행:
//!   systemd-run --user --scope -p MemoryMax=200M -p MemorySwapMax=0 ./target/debug/oom_victim
//! 확인:
//!   종료 시그널이 SIGKILL(9)인지, `journalctl -k | grep -i 'killed process'`, cgroup의 `memory.events`의 `oom_kill`

use memory::*;
use std::fs;

/// 현재 프로세스 cgroup(v2)의 `memory.max` 값을 읽는다.
fn cgroup_limit() -> Option<String> {
    let cg = fs::read_to_string("/proc/self/cgroup").ok()?;
    let rel = cg.lines().find_map(|l| l.strip_prefix("0::"))?.trim().to_string();
    let v = fs::read_to_string(format!("/sys/fs/cgroup{rel}/memory.max")).ok()?;
    Some(v.trim().to_string())
}

fn main() {
    match cgroup_limit().as_deref() {
        Some("max") | None => {
            eprintln!("거부: memory.max 한도가 없는 cgroup입니다. systemd-run --user --scope -p MemoryMax=200M ... 로 실행하세요.");
            std::process::exit(2);
        }
        Some(limit) => println!("cgroup memory.max = {limit} 바이트. 이 한도를 넘기면 OOM kill 됩니다."),
    }
    let mut chunks = Vec::new();
    let mut total = 0;
    loop {
        let p = mmap_anon(16 * MIB);
        // SAFETY: 방금 mmap 한 영역이다.
        unsafe { touch(p, 16 * MIB) };
        chunks.push(p);
        total += 16;
        println!("{total} MiB 확보");
    }
}
