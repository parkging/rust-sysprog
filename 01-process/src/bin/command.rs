//! 01-4 `std::process::Command`
//!
//! 표준 라이브러리의 프로세스 실행 API. 내부적으로 fork+exec(또는 posix_spawn/vfork)을 쓰고,
//! 파이프 생성, `O_CLOEXEC`, 종료 상태 해석을 안전하게 처리해 준다.
//!  - `status()`  : 실행하고 종료까지 기다림 (입출력은 상속)
//!  - `output()`  : 실행하고 stdout/stderr를 파이프로 모아서 반환
//!  - `spawn()`   : 기다리지 않고 `Child`를 돌려줌 → 직접 `wait()` 해야 좀비가 안 생긴다
//!
//! 확인: `strace -f -e trace=clone,clone3,vfork,execve,pipe2,wait4 ./target/debug/command`

use std::process::{Command, Stdio};

fn main() -> std::io::Result<()> {
    // 1) output(): 파이프로 stdout 수집
    let out = Command::new("uname").arg("-r").output()?;
    println!("커널 버전 = {}", String::from_utf8_lossy(&out.stdout).trim());
    println!("종료 상태 = {:?}", out.status);

    // 2) 파이프라인: ls | wc -l  (자식 두 개를 파이프로 연결)
    let ls = Command::new("ls").arg("/etc").stdout(Stdio::piped()).spawn()?;
    let wc = Command::new("wc")
        .arg("-l")
        .stdin(ls.stdout.expect("ls stdout"))
        .output()?;
    println!("/etc 항목 수 = {}", String::from_utf8_lossy(&wc.stdout).trim());

    // 3) 실패하는 명령: 종료 코드를 읽는다
    let status = Command::new("sh").args(["-c", "exit 3"]).status()?;
    println!("sh -c 'exit 3' → code={:?}, success={}", status.code(), status.success());

    // 4) 없는 프로그램: exec 단계의 ENOENT가 에러로 올라온다
    match Command::new("no-such-program").status() {
        Ok(s) => println!("뜻밖의 성공: {s}"),
        Err(e) => println!("없는 프로그램 → {e} (errno={:?})", e.raw_os_error()),
    }
    Ok(())
}
