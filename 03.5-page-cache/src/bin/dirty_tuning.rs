//! 03.5-3 dirty 비율 튜닝 실험 (`vm.dirty_*`)
//!
//! `write`는 캐시 페이지를 더럽히고 곧바로 돌아온다. 더티 페이지가 쌓이면 커널이 두 단계로 반응한다.
//!   - `vm.dirty_background_ratio` 초과 : flusher 스레드가 **백그라운드로** 쓰기 시작 (앱은 영향 없음)
//!   - `vm.dirty_ratio` 초과            : 쓰는 프로세스를 **스로틀링**(write가 느려지고 멈춤) = 지연 급증
//!   - `vm.dirty_expire_centisecs`      : 이 시간(기본 30초)이 지난 더티 페이지는 반드시 기록
//!   - `vm.dirty_writeback_centisecs`   : flusher가 깨어나는 주기(기본 5초)
//! 기준은 "회수 가능 메모리"에 대한 비율이다. 이 예제는 쓰기 지연을 측정해 스로틀링 순간을 찾는다.
//!
//! 사용법: `dirty_tuning [MiB=1024]`  (실험 파일은 끝에 삭제)
//! 값 변경(root): `sudo sysctl vm.dirty_background_ratio=1 vm.dirty_ratio=2` 후 다시 실행해 비교.
//!   실험 뒤에는 원래 값으로 되돌릴 것.

use file::lab_path;
use memory::*;
use std::fs::File;
use std::io::Write;
use std::time::Instant;

fn sysctl(k: &str) -> String {
    std::fs::read_to_string(format!("/proc/sys/vm/{k}")).unwrap_or_default().trim().to_string()
}

fn main() -> std::io::Result<()> {
    let total: usize = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(1024);
    for k in ["dirty_background_ratio", "dirty_ratio", "dirty_expire_centisecs", "dirty_writeback_centisecs"] {
        println!("vm.{k} = {}", sysctl(k));
    }
    println!("MemAvailable = {} MiB → dirty_ratio 기준 약 {} MiB 부근에서 스로틀링 시작(대략)",
        mib(meminfo_kb("MemAvailable")),
        mib(meminfo_kb("MemAvailable")) * sysctl("dirty_ratio").parse::<u64>().unwrap_or(20) / 100);

    let path = lab_path("dirty_tuning.bin");
    let mut f = File::create(&path)?;
    let chunk = vec![0x42u8; MIB];
    let start = Instant::now();
    let (mut max_lat, mut slow, mut max_dirty) = (0f64, 0, 0u64);
    for i in 0..total {
        let t = Instant::now();
        f.write_all(&chunk)?;
        let ms = t.elapsed().as_secs_f64() * 1e3;
        max_lat = max_lat.max(ms);
        if ms > 10.0 {
            slow += 1;
        }
        if i % 16 == 0 {
            let d = mib(meminfo_kb("Dirty"));
            max_dirty = max_dirty.max(d);
            if ms > 10.0 {
                println!("  {i:>5} MiB 지점: write {ms:>7.1} ms  Dirty={d} MiB  Writeback={} MiB", mib(meminfo_kb("Writeback")));
            }
        }
    }
    let el = start.elapsed().as_secs_f64();
    println!("{total} MiB 쓰기: {el:.2}s ({:.0} MiB/s)", total as f64 / el);
    println!("write 최대 지연 {max_lat:.1} ms, 10ms 초과 {slow}회, 관측한 Dirty 최대 {max_dirty} MiB");
    let t = Instant::now();
    f.sync_all()?;
    println!("마지막 fsync {:.0} ms, Dirty={} MiB", t.elapsed().as_secs_f64() * 1e3, mib(meminfo_kb("Dirty")));
    drop(f);
    std::fs::remove_file(path).ok();
    Ok(())
}
