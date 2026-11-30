//! 02-1 fd 열기/읽기/쓰기, offset 공유 (dup, fork)
//!
//! fd(정수)는 프로세스의 fd 테이블 인덱스다. 항목은 커널의 **open file description**(`struct file`)을
//! 가리키고, **파일 offset은 여기에 저장**된다.
//!   - `dup`로 만든 fd  : 같은 description을 가리킴 → offset 공유
//!   - `fork`한 자식    : fd 테이블이 복제되지만 description은 공유 → offset 공유
//!   - 같은 파일을 `open` 두 번 : description이 두 개 → offset 독립
//!
//! 확인: `strace -f -e trace=openat,dup,lseek,read,write ./target/debug/fd_basics`
//!       `cat /proc/<pid>/fdinfo/<fd>` 의 `pos:` 줄

use file::lab_path;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};

fn pos(f: &File) -> i64 {
    // SAFETY: 유효한 fd에 대한 lseek(SEEK_CUR, 0)은 현재 offset만 돌려준다.
    unsafe { libc::lseek(f.as_raw_fd(), 0, libc::SEEK_CUR) as i64 }
}

fn main() -> std::io::Result<()> {
    let path = lab_path("fd_basics.txt");
    std::fs::write(&path, b"0123456789")?;

    // 1) 같은 파일을 두 번 open: 독립된 offset
    let mut a = File::open(&path)?;
    let b = File::open(&path)?;
    let mut buf = [0u8; 4];
    a.read_exact(&mut buf)?;
    println!("open 두 번  : a.pos={} b.pos={}  (독립)", pos(&a), pos(&b));

    // 2) dup: 같은 description을 가리키는 새 fd
    // SAFETY: a의 fd는 유효하고, dup가 돌려준 새 fd의 소유권을 File이 가져간다.
    let mut a2 = unsafe { File::from_raw_fd(libc::dup(a.as_raw_fd())) };
    a2.read_exact(&mut buf)?;
    println!("dup        : a.pos={} a2.pos={} (a2로 읽었는데 a도 움직임 = 공유)", pos(&a), pos(&a2));
    println!("             fd 번호: a={} a2={} (번호는 다르지만 같은 struct file)", a.as_raw_fd(), a2.as_raw_fd());

    // 3) fork: 자식이 읽은 만큼 부모의 offset도 이동
    let mut shared = OpenOptions::new().read(true).open(&path)?;
    // SAFETY: 단일 스레드 프로그램이라 fork 후 자식에서 println/read를 써도 안전하다.
    match unsafe { libc::fork() } {
        0 => {
            let mut c = [0u8; 3];
            shared.read_exact(&mut c).unwrap();
            std::process::exit(0);
        }
        child => {
            let mut st = 0;
            // SAFETY: child는 방금 만든 자식이다.
            unsafe { libc::waitpid(child, &mut st, 0) };
            println!("fork       : 자식이 3바이트 읽은 뒤 부모 pos={} (공유)", pos(&shared));
        }
    }

    // 4) fdinfo로 커널이 보는 offset 확인
    let info = std::fs::read_to_string(format!("/proc/self/fdinfo/{}", a.as_raw_fd()))?;
    println!("fdinfo     : {}", info.lines().next().unwrap_or(""));

    // 5) 쓰기도 마찬가지로 현재 offset에 쓰고 offset을 전진시킨다 (O_APPEND면 항상 끝)
    let mut w = OpenOptions::new().append(true).open(&path)?;
    w.write_all(b"ABC")?;
    println!("append     : 파일 크기={}", std::fs::metadata(&path)?.len());
    Ok(())
}
