//! 03-8 OOM killer와 `oom_score_adj`
//!
//! 메모리를 회수하지 못하면 커널이 프로세스를 골라 `SIGKILL` 한다(OOM killer).
//! 선택 기준은 `/proc/<pid>/oom_score`(메모리 사용량 기반, 높을수록 먼저 죽음)이고,
//! 사용자가 `oom_score_adj`(-1000~+1000)로 보정할 수 있다. -1000이면 제외, +1000이면 우선 희생.
//! cgroup 메모리 한도를 넘으면 시스템 전체가 아니라 **그 cgroup 안에서** OOM이 일어난다.
//!
//! 이 예제는 (1) 점수를 읽고 (2) adj를 바꾸고 (3) 상위 프로세스를 나열한다.
//! 실제로 OOM을 일으키는 `oom_victim`은 별도 바이너리이며, cgroup 한도가 있을 때만 동작한다.
//!
//! 확인: `cat /proc/self/oom_score_adj`, `dmesg | grep -i 'out of memory'`

use std::fs;

fn read(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().to_string()
}

fn main() {
    println!("self oom_score     = {}", read("/proc/self/oom_score"));
    println!("self oom_score_adj = {}", read("/proc/self/oom_score_adj"));

    // 올리는 것(희생되기 쉽게)은 일반 사용자도 가능, 내리는 것은 CAP_SYS_RESOURCE가 필요
    match fs::write("/proc/self/oom_score_adj", "500") {
        Ok(()) => println!("adj=500으로 변경 → oom_score = {} (희생 우선순위 상승)", read("/proc/self/oom_score")),
        Err(e) => println!("adj 변경 실패: {e}"),
    }
    match fs::write("/proc/self/oom_score_adj", "-500") {
        Ok(()) => println!("adj=-500 성공"),
        Err(e) => println!("adj=-500 실패: {e}  (이미 올린 값을 권한 없이 낮출 수 없다)"),
    }

    // 상위 oom_score 프로세스
    let mut v: Vec<(u32, u32, String)> = fs::read_dir("/proc").unwrap().flatten().filter_map(|e| {
        let pid: u32 = e.file_name().to_str()?.parse().ok()?;
        let score: u32 = read(&format!("/proc/{pid}/oom_score")).parse().ok()?;
        let comm = read(&format!("/proc/{pid}/comm"));
        Some((score, pid, comm))
    }).collect();
    v.sort_by(|a, b| b.cmp(a));
    println!("--- oom_score 상위 5 (먼저 죽을 후보) ---");
    for (s, pid, comm) in v.iter().take(5) {
        println!("{s:>5}  pid={pid:<8} {comm}");
    }
}
