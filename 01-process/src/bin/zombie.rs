//! 01-2 좀비 프로세스 만들기와 회수
//!
//! 자식이 종료해도 커널은 task_struct의 최소 정보(종료 상태 등)를 남겨 둔다.
//! 부모가 `wait`로 읽어 갈 때까지 남아 있는 이 상태가 좀비(Z)다.
//! 좀비는 메모리와 fd는 이미 반납했지만 pid 슬롯을 차지한다. 많이 쌓이면 pid가 고갈된다.
//!
//! 확인(실행 중 다른 터미널에서): `ps -o pid,ppid,stat,comm --ppid <부모pid>`
//!   또는 이 프로그램이 직접 `/proc/<pid>/stat`의 상태 문자를 출력한다.

use nix::sys::wait::waitpid;
use nix::unistd::{fork, ForkResult, Pid};
use std::fs;
use std::process::exit;
use std::thread::sleep;
use std::time::Duration;

/// `/proc/<pid>/stat`에서 상태 문자(R, S, Z ...)를 읽는다. 없으면 None.
fn state_of(pid: Pid) -> Option<char> {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // 형식: "pid (comm) S ppid ..."  comm에 공백/괄호가 있을 수 있어 마지막 ')'를 기준으로 자른다
    let after = &stat[stat.rfind(')')? + 2..];
    after.chars().next()
}

fn main() {
    // SAFETY: 단일 스레드 프로그램이다.
    match unsafe { fork() }.expect("fork 실패") {
        ForkResult::Child => exit(0), // 자식은 즉시 종료
        ForkResult::Parent { child } => {
            sleep(Duration::from_millis(200)); // 자식이 종료할 시간을 준다
            println!("wait 전 : 자식 {child} 상태 = {:?}  (Z면 좀비)", state_of(child));

            // 회수
            waitpid(child, None).expect("waitpid 실패");
            println!("wait 후 : 자식 {child} 상태 = {:?}  (None이면 완전히 사라짐)", state_of(child));
        }
    }
}
