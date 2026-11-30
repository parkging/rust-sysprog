//! 02-8 `fsync`/`fdatasync`/`sync_file_range`와 dirty page
//!
//! `write`가 성공해도 데이터는 **페이지 캐시의 더티 페이지**일 뿐이다. 디스크에는 나중에(writeback)
//! 내려간다. 전원이 나가면 사라질 수 있다.
//!   - `fsync`            : 데이터 + 메타데이터(크기, mtime 등)를 디스크에 내리고 끝날 때까지 대기
//!   - `fdatasync`        : 데이터와, 읽는 데 필요한 메타데이터(크기 변화 등)만. mtime은 생략 가능해서 더 가볍다
//!   - `sync_file_range`  : 범위를 지정한 비동기 시작/대기. **내구성 보장 아님**(메타데이터 안 내림)
//! `/proc/meminfo`의 `Dirty`/`Writeback`이 write 직후 늘고 sync 뒤 줄어드는 것을 본다.
//!
//! 확인: `watch -n0.5 'grep -E "Dirty|Writeback:" /proc/meminfo'` 를 옆 터미널에서
//!       `strace -T -e trace=fsync,fdatasync,sync_file_range ./target/debug/fsync_dirty`

use file::{lab_path, meminfo_kb, timed};
use std::fs::File;
use std::io::Write;
use std::os::fd::AsRawFd;

const SIZE: usize = 64 << 20;

fn dirty() -> u64 {
    meminfo_kb("Dirty").unwrap_or(0) / 1024
}

fn write_dirty(path: &std::path::Path) -> std::io::Result<File> {
    let mut f = File::create(path)?;
    let chunk = vec![0x5Au8; 1 << 20];
    for _ in 0..SIZE >> 20 {
        f.write_all(&chunk)?;
    }
    Ok(f)
}

fn main() -> std::io::Result<()> {
    let path = lab_path("dirty.bin");

    println!("시작 Dirty = {} MiB", dirty());
    let f = timed("write 64MiB (캐시에만 씀)", || write_dirty(&path))?;
    println!("write 직후 Dirty = {} MiB  (아직 디스크에 없음)", dirty());

    timed("fsync (디스크까지 대기)", || f.sync_all())?;
    println!("fsync 후   Dirty = {} MiB", dirty());

    // fdatasync: 크기 변화처럼 데이터 접근에 필요한 메타데이터만 같이 내린다
    let f = write_dirty(&path)?;
    timed("fdatasync", || f.sync_data())?;

    // sync_file_range: 비동기 시작. 호출은 곧바로 반환되고 writeback은 백그라운드에서 진행
    let f = write_dirty(&path)?;
    // SAFETY: 유효한 fd이고 범위는 파일 크기 안이다.
    timed("sync_file_range(WRITE) 호출 자체", || unsafe {
        libc::sync_file_range(f.as_raw_fd(), 0, SIZE as i64, libc::SYNC_FILE_RANGE_WRITE);
    });
    println!("호출 직후 Dirty = {} MiB  (빠른 SSD에서는 이미 내려갔을 수 있다. 호출이 대기하지 않는다는 점이 핵심)", dirty());
    println!("→ sync_file_range만으로는 크래시 시 내구성을 보장하지 못한다. 저장이 필요하면 fsync/fdatasync.");
    Ok(())
}
