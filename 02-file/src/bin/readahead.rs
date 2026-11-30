//! 02-7 readahead 관찰
//!
//! 커널은 순차 접근을 감지하면 요청보다 앞쪽을 **미리 읽어(readahead)** 둔다. 창 크기는
//! 블록 디바이스의 `read_ahead_kb`(기본 128KiB)에서 시작해 순차가 이어지면 커진다.
//! 이 예제는 같은 4KiB 순차 읽기를 readahead를 켠 채/끈 채(`POSIX_FADV_RANDOM`) 비교한다.
//! 끄면 4KiB마다 디바이스 I/O를 기다려야 해서 크게 느려진다.
//!
//! 확인: `cat /sys/block/<dev>/queue/read_ahead_kb`, `blockdev --getra /dev/<dev>`
//!       `iostat -x 1` 에서 avgrq-sz(평균 요청 크기) 비교

use file::{evict, make_file, timed};
use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;

const SIZE: usize = 64 << 20;
const BLK: usize = 4096;

fn seq_read(f: &File) -> std::io::Result<()> {
    let mut buf = [0u8; BLK];
    let mut off = 0u64;
    while (off as usize) < SIZE {
        f.read_exact_at(&mut buf, off)?;
        off += BLK as u64;
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let path = make_file("readahead.bin", SIZE)?;
    let f = File::open(&path)?;

    evict(&f)?;
    timed("순차 4KiB 읽기 (readahead ON)", || seq_read(&f))?;

    evict(&f)?;
    // SAFETY: 유효한 fd에 대한 힌트 호출이다. RANDOM은 readahead를 끈다.
    unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_RANDOM) };
    timed("순차 4KiB 읽기 (readahead OFF)", || seq_read(&f))?;
    println!("→ 같은 접근 패턴인데 readahead 유무로 시간이 크게 달라진다.");
    Ok(())
}
