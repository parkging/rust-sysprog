//! 03.5-5 `/proc/<pid>/pagemap`으로 가상 주소와 물리 프레임 확인
//!
//! `/proc/self/pagemap`은 가상 페이지마다 **8바이트 항목**을 가진다. 가상 주소 `va`의 항목 위치는
//! `(va / 4096) * 8`. 항목의 비트:
//!   63 present(물리 메모리에 있음)   62 swapped   61 file-page 또는 shared-anon
//!   56 exclusively mapped(이 프로세스만 매핑)   55 soft-dirty   0~54 PFN(물리 프레임 번호)
//! PFN은 **CAP_SYS_ADMIN이 없으면 0으로 가려진다**(보안: 물리 주소 노출 방지). 나머지 비트는 일반 사용자도 볼 수 있다.
//!
//! 이 예제는 같은 영역이 어떤 상태 변화를 겪는지 비트로 보여 준다.
//! 확인: `sudo ./target/debug/pagemap` 으로 실행하면 PFN도 나온다.

use memory::*;
use std::fs::File;
use std::os::unix::fs::FileExt;

fn entry(pm: &File, va: usize) -> u64 {
    let mut b = [0u8; 8];
    pm.read_exact_at(&mut b, (va / PAGE * 8) as u64).expect("pagemap 읽기 실패");
    u64::from_le_bytes(b)
}

fn describe(e: u64) -> String {
    let pfn = e & ((1 << 55) - 1);
    format!("present={} swapped={} file/shared={} exclusive={} PFN={}",
        e >> 63 & 1, e >> 62 & 1, e >> 61 & 1, e >> 56 & 1,
        if pfn == 0 { "가려짐(권한 없음)".to_string() } else { format!("{pfn:#x}") })
}

fn main() -> std::io::Result<()> {
    let pm = File::open("/proc/self/pagemap")?;
    let p = mmap_anon(4 * PAGE);
    let va = p as usize;

    println!("[익명 4페이지] 시작 주소 {va:#x}");
    println!("쓰기 전  : {}", describe(entry(&pm, va)));
    // SAFETY: 방금 mmap 한 영역의 첫 페이지.
    unsafe { p.write_volatile(1) };
    println!("쓴 뒤    : {}  ← 첫 페이지만 present", describe(entry(&pm, va)));
    println!("안 쓴 쪽 : {}", describe(entry(&pm, va + PAGE)));

    // 같은 데이터를 읽기만 하면 "0 페이지" 공유 매핑이 될 수 있다
    // SAFETY: 매핑 범위 안이다.
    let _ = unsafe { p.add(2 * PAGE).read_volatile() };
    println!("읽기만   : {}  ← 읽기만 한 익명 페이지는 쓰기 없이 매핑됨(exclusive=0, 공용 zero page로 추정. PFN은 root만 확인 가능)", describe(entry(&pm, va + 2 * PAGE)));

    // fork 후 exclusive 비트 변화: 자식과 공유되는 동안은 exclusive=0
    // SAFETY: 단일 스레드 프로그램이다.
    match unsafe { libc::fork() } {
        0 => {
            let pm = File::open("/proc/self/pagemap").unwrap();
            println!("fork 후 자식 : {}  ← 부모와 공유(COW)라 exclusive=0", describe(entry(&pm, va)));
            // SAFETY: 자식 주소공간의 같은 페이지. 쓰면 COW로 복제된다.
            unsafe { p.write_volatile(2) };
            println!("자식이 쓴 뒤 : {}  ← 복제되어 exclusive=1", describe(entry(&pm, va)));
            std::process::exit(0);
        }
        child => {
            let mut st = 0;
            // SAFETY: 방금 만든 자식을 기다린다.
            unsafe { libc::waitpid(child, &mut st, 0) };
            println!("자식 종료 후 부모: {}", describe(entry(&pm, va)));
        }
    }

    // 파일 매핑: 캐시된 파일 페이지는 file/shared=1
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let f = File::open(&path)?;
    use std::os::fd::AsRawFd;
    // SAFETY: 읽기 전용 파일 매핑.
    let m = unsafe { libc::mmap(std::ptr::null_mut(), PAGE, libc::PROT_READ, libc::MAP_SHARED, f.as_raw_fd(), 0) } as *const u8;
    let mva = m as usize;
    println!("[파일 매핑] 접근 전: {}", describe(entry(&pm, mva)));
    // SAFETY: 매핑 범위 안이다.
    let _ = unsafe { m.read_volatile() };
    println!("[파일 매핑] 접근 후: {}  ← 페이지 캐시 페이지를 직접 매핑 (file=1)", describe(entry(&pm, mva)));
    Ok(())
}
