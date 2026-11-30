//! 03-5 `mlock`/`mlockall`
//!
//! `mlock`은 지정한 페이지를 **물리 메모리에 고정**한다. 스왑 아웃되지 않고, 접근 시 major fault가 없다.
//! 지연에 민감한 코드(리얼타임, 암호 키 보관)가 쓴다. 한도는 `RLIMIT_MEMLOCK`이고,
//! `CAP_IPC_LOCK` 권한이 있으면 한도를 넘길 수 있다.
//! 고정된 양은 `/proc/self/status`의 `VmLck`으로 본다.
//!
//! 확인: `ulimit -l`, `grep VmLck /proc/self/status`

use memory::*;

fn limit() -> (u64, u64) {
    // SAFETY: 구조체에 값을 채우는 호출이다.
    unsafe {
        let mut r: libc::rlimit = std::mem::zeroed();
        libc::getrlimit(libc::RLIMIT_MEMLOCK, &mut r);
        (r.rlim_cur, r.rlim_max)
    }
}

fn try_lock(label: &str, p: *mut u8, len: usize) {
    // SAFETY: p는 len 바이트 유효 매핑이다.
    let rc = unsafe { libc::mlock(p.cast(), len) };
    if rc == 0 {
        println!("{label:<18} 성공   VmLck={} KiB", status_kb("VmLck"));
    } else {
        println!("{label:<18} 실패   {} ", std::io::Error::last_os_error());
    }
}

fn main() {
    let (cur, max) = limit();
    let show = |v: u64| if v == u64::MAX { "무제한".to_string() } else { format!("{} KiB", v / 1024) };
    println!("RLIMIT_MEMLOCK: soft={} hard={}", show(cur), show(max));

    let len = 64 * MIB;
    let p = mmap_anon(len);
    println!("mlock 전 VmLck={} KiB, RSS={} MiB (아직 아무 페이지도 올라오지 않음)", status_kb("VmLck"), mib(status_kb("VmRSS")));

    // 작은 영역은 한도 안에서 성공한다
    try_lock("mlock 1MiB", p, MIB);
    // 한도를 넘으면 ENOMEM (CAP_IPC_LOCK이 없을 때)
    try_lock("mlock 64MiB", p, len);
    println!("mlock 후 RSS={} MiB  (mlock은 접근하지 않아도 페이지를 미리 올린다)", mib(status_kb("VmRSS")));

    // SAFETY: 잠근 영역을 해제한다.
    unsafe { libc::munlock(p.cast(), len) };
    println!("munlock 후 VmLck={} KiB", status_kb("VmLck"));
}
