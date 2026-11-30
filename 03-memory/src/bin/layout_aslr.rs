//! 03-2 스택/힙/익명 매핑 레이아웃과 ASLR
//!
//! 프로세스 주소 공간은 코드(text), 데이터(static), 힙(brk), mmap 영역, 스택으로 나뉜다.
//! **ASLR**(주소 공간 배치 무작위화)은 실행마다 이 영역들의 시작 주소를 바꿔서
//! 공격자가 주소를 예측하기 어렵게 한다. (`/proc/sys/kernel/randomize_va_space`: 0=끔, 1=일부, 2=전체)
//!
//! 이 예제를 여러 번 실행해서 주소가 바뀌는지 본다.
//! 확인: `for i in 1 2 3; do ./target/debug/layout_aslr | head -8; done`
//!       `setarch -R ./target/debug/layout_aslr`  (ASLR을 이 프로세스만 끔 → 주소 고정)

use memory::*;

static STATIC_VAR: u64 = 0xCAFE;

fn code_marker() {}

fn main() {
    let stack_var = 0u64;
    let heap_box = Box::new(0u64);
    let big_vec = vec![0u8; 4 * MIB]; // glibc malloc은 큰 할당을 mmap으로 처리한다 (03-4)
    let anon = mmap_anon(MIB);
    // SAFETY: 이미 로드된 libc 심볼의 주소만 읽는다.
    let libc_fn = libc::getpid as *const () as usize;

    println!("ASLR(randomize_va_space) = {}", std::fs::read_to_string("/proc/sys/kernel/randomize_va_space").unwrap().trim());
    println!("{:<18}{:#018x}", "코드(fn)", code_marker as *const () as usize);
    println!("{:<18}{:#018x}", "static 데이터", &STATIC_VAR as *const _ as usize);
    println!("{:<18}{:#018x}", "힙(Box, 작은 할당)", &*heap_box as *const _ as usize);
    println!("{:<18}{:#018x}", "큰 Vec(4MiB)", big_vec.as_ptr() as usize);
    println!("{:<18}{:#018x}", "mmap 익명", anon as usize);
    println!("{:<18}{:#018x}", "libc 함수", libc_fn);
    println!("{:<18}{:#018x}", "스택 변수", &stack_var as *const _ as usize);

    // 각 주소가 /proc/self/maps 의 어느 영역에 속하는지 찾는다
    let maps = std::fs::read_to_string("/proc/self/maps").unwrap();
    println!("--- 소속 영역 ---");
    for (name, addr) in [
        ("코드", code_marker as *const () as usize), ("static", &STATIC_VAR as *const _ as usize),
        ("힙", &*heap_box as *const _ as usize), ("큰 Vec", big_vec.as_ptr() as usize),
        ("mmap", anon as usize), ("libc", libc_fn), ("스택", &stack_var as *const _ as usize),
    ] {
        let line = maps.lines().find(|l| {
            let r = l.split_whitespace().next().unwrap();
            let (a, b) = r.split_once('-').unwrap();
            let (a, b) = (usize::from_str_radix(a, 16).unwrap(), usize::from_str_radix(b, 16).unwrap());
            (a..b).contains(&addr)
        });
        let desc = line.map(|l| l.split_whitespace().skip(1).take(1).chain(l.split_whitespace().skip(5)).collect::<Vec<_>>().join(" ")).unwrap_or_default();
        println!("{name:<8} → {desc}");
    }
}
