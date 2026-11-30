//! 02-6 `fadvise`
//!
//! `posix_fadvise(fd, off, len, advice)`는 커널에 접근 패턴을 알려 주는 **힌트**다.
//!   - `WILLNEED`   : 곧 읽을 것이다 → 미리 비동기로 캐시에 올려 둔다(readahead 시작)
//!   - `DONTNEED`   : 다 썼다 → 깨끗한 페이지는 캐시에서 버려도 된다
//!   - `SEQUENTIAL` : 순차 접근 → readahead 창을 두 배로 키운다
//!   - `RANDOM`     : 임의 접근 → readahead를 끈다
//! 힌트이므로 커널이 따르지 않을 수도 있다. `mincore`로 실제 효과를 확인한다.
//!
//! 확인: `strace -e trace=fadvise64 ./target/debug/fadvise_demo`

use file::{bar, make_file, resident_pages};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::thread::sleep;
use std::time::Duration;

const SIZE: usize = 64 << 20;

fn advise(f: &File, off: i64, len: i64, adv: i32) {
    // SAFETY: 유효한 fd에 대한 힌트 호출이다.
    let rc = unsafe { libc::posix_fadvise(f.as_raw_fd(), off, len, adv) };
    assert_eq!(rc, 0, "posix_fadvise 실패 rc={rc}");
}

fn main() -> std::io::Result<()> {
    let path = make_file("fadvise.bin", SIZE)?;
    let f = File::open(&path)?;

    file::evict(&f)?;
    let (r, t) = resident_pages(&f)?;
    println!("DONTNEED 후          {}", bar(r, t));

    // 앞쪽 절반만 WILLNEED
    advise(&f, 0, (SIZE / 2) as i64, libc::POSIX_FADV_WILLNEED);
    sleep(Duration::from_millis(500)); // 비동기 readahead가 끝날 시간
    let (r, t) = resident_pages(&f)?;
    println!("앞 50% WILLNEED 후   {}  (읽지 않았는데 올라옴)", bar(r, t));
    // 요청은 50%였지만 실제로는 그보다 적게 올라온다. WILLNEED는 힌트이고,
    // 커널은 한 번에 올리는 readahead 양에 상한을 둔다. 힌트는 "보장"이 아니다.

    // 다시 버린다
    advise(&f, 0, 0, libc::POSIX_FADV_DONTNEED);
    let (r, t) = resident_pages(&f)?;
    println!("DONTNEED 재호출 후   {}", bar(r, t));
    Ok(())
}
