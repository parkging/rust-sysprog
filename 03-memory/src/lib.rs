//! 03, 03.5단계 예제 공용 도우미: `/proc` 파서와 작은 유틸.

use std::collections::BTreeMap;
use std::fs;

pub const PAGE: usize = 4096;
pub const MIB: usize = 1 << 20;

/// `key:   1234 kB` 형식의 파일에서 값(kB)을 읽는다. (`/proc/meminfo`, `/proc/self/status`)
fn kb_from(path: &str, key: &str) -> Option<u64> {
    let s = fs::read_to_string(path).ok()?;
    s.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k == key).then(|| v.trim().trim_end_matches("kB").trim().parse().ok())?
    })
}

pub fn meminfo_kb(key: &str) -> u64 {
    kb_from("/proc/meminfo", key).unwrap_or(0)
}

pub fn status_kb(key: &str) -> u64 {
    kb_from("/proc/self/status", key).unwrap_or(0)
}

/// `/proc/vmstat` 카운터 하나. (`pgfault`, `pgmajfault`, `pgscan_*` 등)
pub fn vmstat(key: &str) -> u64 {
    fs::read_to_string("/proc/vmstat")
        .ok()
        .and_then(|s| s.lines().find_map(|l| {
            let (k, v) = l.split_once(' ')?;
            (k == key).then(|| v.parse().ok())?
        }))
        .unwrap_or(0)
}

/// `/proc/<pid>/smaps_rollup`의 합계를 `{항목: kB}`로 읽는다. (Rss, Pss, Private_Dirty ...)
pub fn smaps_rollup(pid: impl std::fmt::Display) -> BTreeMap<String, u64> {
    let mut m = BTreeMap::new();
    if let Ok(s) = fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
        for l in s.lines().skip(1) {
            if let Some((k, v)) = l.split_once(':') {
                if let Ok(n) = v.trim().trim_end_matches("kB").trim().parse::<u64>() {
                    m.insert(k.to_string(), n);
                }
            }
        }
    }
    m
}

/// (minor fault, major fault) 누적 횟수.
pub fn faults() -> (i64, i64) {
    // SAFETY: 0으로 초기화한 구조체에 커널이 채워 준다.
    unsafe {
        let mut ru: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &mut ru);
        (ru.ru_minflt, ru.ru_majflt)
    }
}

/// 익명 메모리를 mmap 한다(아직 물리 메모리 없음).
pub fn mmap_anon(len: usize) -> *mut u8 {
    // SAFETY: 익명 개인 매핑이다. 실패 시 MAP_FAILED.
    let p = unsafe {
        libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0)
    };
    assert_ne!(p, libc::MAP_FAILED, "mmap 실패: {}", std::io::Error::last_os_error());
    p.cast()
}

/// 각 페이지의 첫 바이트를 써서 물리 페이지를 실제로 할당시킨다(페이지 폴트 유발).
///
/// # Safety
/// `p`부터 `len` 바이트가 쓰기 가능한 유효 매핑이어야 한다.
pub unsafe fn touch(p: *mut u8, len: usize) {
    let mut off = 0;
    while off < len {
        p.add(off).write_volatile(1);
        off += PAGE;
    }
}

pub fn mib(kb: u64) -> u64 {
    kb / 1024
}
