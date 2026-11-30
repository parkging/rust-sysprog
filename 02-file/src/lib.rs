//! 02단계 예제들이 함께 쓰는 도우미.
//!
//! 페이지 캐시 실험은 파일시스템이 중요하다. `/tmp`는 tmpfs일 수 있어서(O_DIRECT 불가,
//! 캐시 개념이 다름) 실험 파일은 워크스페이스의 `target/lab/` 아래에 만든다.

use std::fs::{self, File};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::Instant;

pub const PAGE: usize = 4096;

/// 실험용 파일 경로. 디렉터리가 없으면 만든다.
pub fn lab_path(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/lab");
    fs::create_dir_all(&dir).expect("lab 디렉터리 생성 실패");
    dir.join(name)
}

/// `size` 바이트짜리 파일을 만들고 디스크까지 내린다. 이미 크기가 맞으면 재사용.
pub fn make_file(name: &str, size: usize) -> io::Result<PathBuf> {
    let path = lab_path(name);
    if fs::metadata(&path).map(|m| m.len() as usize == size).unwrap_or(false) {
        return Ok(path);
    }
    let mut f = File::create(&path)?;
    let chunk = vec![0xABu8; 1 << 20];
    let mut left = size;
    while left > 0 {
        let n = left.min(chunk.len());
        f.write_all(&chunk[..n])?;
        left -= n;
    }
    f.sync_all()?;
    Ok(path)
}

/// 이 파일의 (깨끗한) 페이지 캐시를 버린다. root가 필요 없다.
/// 더티 페이지는 버려지지 않으므로 먼저 fsync 한다.
pub fn evict(f: &File) -> io::Result<()> {
    f.sync_all()?;
    // SAFETY: 유효한 fd이고 offset=0, len=0은 "파일 끝까지"를 뜻한다.
    let rc = unsafe { libc::posix_fadvise(f.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED) };
    if rc != 0 {
        return Err(io::Error::from_raw_os_error(rc));
    }
    Ok(())
}

/// 파일 전체를 mmap 해서 `mincore`로 **캐시에 올라와 있는 페이지 수**를 센다.
/// 반환: (상주 페이지 수, 전체 페이지 수)
pub fn resident_pages(f: &File) -> io::Result<(usize, usize)> {
    let len = f.metadata()?.len() as usize;
    if len == 0 {
        return Ok((0, 0));
    }
    let pages = len.div_ceil(PAGE);
    // SAFETY: 읽기 전용 공유 매핑이고, 만든 뒤 mincore만 호출한다. 내용은 접근하지 않으므로
    // 페이지 폴트(= 캐시 적재)가 일어나지 않는다.
    unsafe {
        let addr = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_SHARED, f.as_raw_fd(), 0);
        if addr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        let mut vec = vec![0u8; pages];
        let rc = libc::mincore(addr, len, vec.as_mut_ptr());
        let err = io::Error::last_os_error();
        libc::munmap(addr, len);
        if rc != 0 {
            return Err(err);
        }
        Ok((vec.iter().filter(|b| **b & 1 == 1).count(), pages))
    }
}

/// `/proc/meminfo`에서 항목(kB 단위) 하나를 읽는다. 예: "Dirty", "Cached".
pub fn meminfo_kb(key: &str) -> Option<u64> {
    let s = fs::read_to_string("/proc/meminfo").ok()?;
    s.lines().find_map(|l| {
        let (k, v) = l.split_once(':')?;
        (k == key).then(|| v.trim().trim_end_matches(" kB").trim().parse().ok())?
    })
}

/// 시간 재기 도우미.
pub fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    println!("{label:<34} {:>9.1} ms", t.elapsed().as_secs_f64() * 1000.0);
    r
}

/// 상주 비율을 막대로 보여 준다.
pub fn bar(resident: usize, total: usize) -> String {
    let w = 40;
    let filled = if total == 0 { 0 } else { resident * w / total };
    format!("[{}{}] {resident}/{total} pages ({:.0}%)", "#".repeat(filled), ".".repeat(w - filled),
        if total == 0 { 0.0 } else { resident as f64 * 100.0 / total as f64 })
}
