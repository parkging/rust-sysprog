//! 01-3 `exec` 계열
//!
//! exec는 **새 프로세스를 만들지 않는다.** 현재 프로세스의 주소공간을 새 프로그램으로 교체한다.
//! pid는 그대로고, 열린 fd는 `O_CLOEXEC`가 아니면 유지된다. exec가 성공하면 이후 코드는 실행되지 않는다.
//! 보통 `fork` 후 자식에서 `exec`를 부르는 조합으로 "새 프로그램 실행"을 만든다.
//!
//! 확인: `strace -f -e trace=clone,clone3,execve ./target/debug/exec_demo`

use nix::sys::wait::waitpid;
use nix::unistd::{execvp, fork, getpid, ForkResult};
use std::ffi::CString;

fn main() {
    println!("[부모] pid={}", getpid());

    // SAFETY: 단일 스레드 프로그램이다.
    match unsafe { fork() }.expect("fork 실패") {
        ForkResult::Child => {
            println!("[자식] exec 전 pid={}", getpid());
            let prog = CString::new("echo").unwrap();
            let args = [
                CString::new("echo").unwrap(), // argv[0]
                CString::new("exec로 교체된 자식입니다").unwrap(),
            ];
            // 성공하면 돌아오지 않는다. 돌아왔다면 실패다.
            let err = execvp(&prog, &args).unwrap_err();
            eprintln!("[자식] exec 실패: {err}");
            std::process::exit(127);
        }
        ForkResult::Parent { child } => {
            waitpid(child, None).unwrap();
            println!("[부모] 자식 {child} 종료 확인");
        }
    }
}
