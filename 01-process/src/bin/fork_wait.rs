//! 01-1 `fork` + `wait`
//!
//! fork는 호출한 프로세스의 복사본(자식)을 만든다. 반환값이 갈린다.
//!   부모: 자식의 pid  /  자식: 0
//! 자식은 부모의 주소공간을 COW(copy-on-write)로 공유하다가 쓰는 순간 페이지가 복제된다.
//! 부모는 `waitpid`로 자식의 종료 상태를 회수한다. 회수하지 않으면 좀비가 된다. (01-2)
//!
//! 확인: `strace -f -e trace=clone,clone3,wait4,exit_group ./target/debug/fork_wait`
//!   (glibc의 fork는 내부적으로 clone/clone3 syscall을 부른다)

use nix::sys::wait::{waitpid, WaitStatus};
use nix::unistd::{fork, getpid, getppid, ForkResult};
use std::process::exit;

fn main() {
    let mut counter = 100; // 부모와 자식이 "같은 값에서 출발"하는지 확인용

    // SAFETY: 이 프로그램은 단일 스레드라서 fork 후 자식에서 async-signal-unsafe
    // 함수(할당 등)를 써도 락이 잠긴 채 복제될 위험이 없다.
    // 멀티스레드 프로그램에서는 fork 직후 exec 외에 할 수 있는 일이 매우 제한된다. (10단계)
    match unsafe { fork() }.expect("fork 실패") {
        ForkResult::Child => {
            counter += 1; // 이 쓰기 순간에 COW로 해당 페이지가 자식 몫으로 복제된다
            println!("[자식] pid={} ppid={} counter={counter}", getpid(), getppid());
            exit(7); // 종료 코드 7
        }
        ForkResult::Parent { child } => {
            println!("[부모] pid={} 자식 pid={child} counter={counter}", getpid());
            match waitpid(child, None).expect("waitpid 실패") {
                WaitStatus::Exited(pid, code) => {
                    println!("[부모] 자식 {pid} 정상 종료, 종료 코드={code}");
                }
                WaitStatus::Signaled(pid, sig, core) => {
                    println!("[부모] 자식 {pid} 시그널 {sig:?}로 종료 (core={core})");
                }
                other => println!("[부모] 기타 상태: {other:?}"),
            }
            // 자식이 counter를 바꿨어도 부모의 값은 그대로다 (주소공간이 분리됨)
            println!("[부모] counter={counter} (자식의 변경은 보이지 않는다)");
        }
    }
}
