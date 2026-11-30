//! 02-4 페이지 캐시 히트/미스 측정
//!
//! `read`는 먼저 **페이지 캐시**(파일 내용을 담은 커널 메모리)를 찾는다.
//!   - 있으면(hit): 커널 메모리 → 유저 버퍼 복사만. 매우 빠름
//!   - 없으면(miss): 블록 디바이스에서 읽어 캐시에 채운 뒤 복사. 느림
//! 두 번째 읽기가 훨씬 빠른 이유다. 이 예제는 같은 파일을 cold → warm → 다시 evict 순으로 읽는다.
//! root 없이 캐시를 비우기 위해 `posix_fadvise(DONTNEED)`를 쓴다 (깨끗한 페이지만 버려짐).
//!
//! 확인: `perf stat -e major-faults,minor-faults` 또는 `iostat -x 1` 로 디스크 읽기 확인,
//!       `grep -E '^(Cached|Dirty)' /proc/meminfo`

use file::{make_file, meminfo_kb, timed};
use std::fs::File;
use std::io::Read;

const SIZE: usize = 256 << 20; // 256 MiB

fn read_all(f: &mut File) -> std::io::Result<usize> {
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0;
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(total);
        }
        total += n;
    }
}

fn main() -> std::io::Result<()> {
    let path = make_file("pagecache.bin", SIZE)?;
    let mut f = File::open(&path)?;

    file::evict(&f)?;
    println!("Cached(전체) = {} MiB", meminfo_kb("Cached").unwrap_or(0) / 1024);

    timed("1) cold read (캐시 miss)", || read_all(&mut f))?;
    println!("Cached(전체) = {} MiB  (읽은 만큼 증가)", meminfo_kb("Cached").unwrap_or(0) / 1024);

    use std::io::Seek;
    f.rewind()?;
    timed("2) warm read (캐시 hit)", || read_all(&mut f))?;

    file::evict(&f)?;
    f.rewind()?;
    timed("3) evict 후 다시 cold read", || read_all(&mut f))?;
    Ok(())
}
