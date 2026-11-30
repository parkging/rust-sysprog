//! 01-5 `posix_spawn`
//!
//! fork + exec를 한 번의 호출로 합친 API. fork 후 자식이 곧바로 exec할 때,
//! 주소공간 전체를 복제하는 비용(특히 메모리를 많이 쓰는 프로세스)을 피할 수 있다.
//! glibc는 내부적으로 `clone(CLONE_VM | CLONE_VFORK)`를 써서 부모 주소공간을 복사하지 않고 빌려 쓴다.
//!
//! 확인: `strace -f -e trace=clone,clone3,vfork,execve ./target/debug/posix_spawn`
//!   → `fork_wait`의 clone 플래그와 비교해 보자.

use std::ffi::CString;
use std::ptr;

fn main() {
    let path = CString::new("echo").unwrap();
    let args = [
        CString::new("echo").unwrap(),
        CString::new("posix_spawn으로 시작된 프로세스").unwrap(),
    ];
    // execvp 스타일의 argv: 포인터 배열 + 끝에 NULL
    let mut argv: Vec<*mut libc::c_char> = args.iter().map(|a| a.as_ptr() as *mut _).collect();
    argv.push(ptr::null_mut());

    let mut pid: libc::pid_t = 0;
    // SAFETY: path/argv는 호출이 끝날 때까지 유효하고, argv는 NULL로 끝난다.
    // file_actions/attr에 NULL을 주면 기본 동작이다. envp는 현재 환경을 그대로 넘긴다.
    let rc = unsafe {
        libc::posix_spawnp(
            &mut pid,
            path.as_ptr(),
            ptr::null(),
            ptr::null(),
            argv.as_ptr(),
            environ(),
        )
    };
    if rc != 0 {
        // posix_spawn은 errno가 아니라 에러 코드를 직접 반환한다.
        eprintln!("posix_spawnp 실패: {}", std::io::Error::from_raw_os_error(rc));
        return;
    }
    println!("[부모] 자식 pid={pid}");

    let mut status = 0;
    // SAFETY: pid는 방금 만든 자식이고 status는 유효한 포인터다.
    unsafe { libc::waitpid(pid, &mut status, 0) };
    println!(
        "[부모] 종료 확인: exited={} code={}",
        libc::WIFEXITED(status),
        libc::WEXITSTATUS(status)
    );
}

unsafe fn environ() -> *const *mut libc::c_char {
    extern "C" {
        static environ: *const *mut libc::c_char;
    }
    environ
}
