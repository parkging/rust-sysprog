//! 02-9 `O_DIRECT`와 `O_SYNC`
//!
//! `O_DIRECT`는 **페이지 캐시를 우회**해 유저 버퍼와 디바이스 사이에서 직접 DMA 한다.
//! 조건: 버퍼 주소, 길이, 파일 offset이 모두 디바이스 논리 블록 크기(보통 512B 또는 4KiB)의 배수여야 한다.
//! 맞지 않으면 `EINVAL`. DB가 자체 버퍼 풀을 쓰면서 이중 캐싱을 피하려고 쓴다.
//! `O_SYNC`는 모든 `write`가 디스크에 내려갈 때까지 기다린다(write마다 fsync와 비슷).
//!
//! `mincore`로 보면 O_DIRECT로 읽은 파일은 캐시에 올라오지 않는다. 일반 read와 비교한다.
//! tmpfs 등 일부 파일시스템은 O_DIRECT를 지원하지 않는다(여기서는 ext4 등 디스크 FS 가정).
//!
//! 확인: `strace -e trace=openat,read ./target/debug/direct_io` 에서 `O_DIRECT` 플래그

use file::{bar, evict, make_file, resident_pages, timed, PAGE};
use std::alloc::{alloc, dealloc, Layout};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::os::unix::fs::{FileExt, OpenOptionsExt};

const SIZE: usize = 64 << 20;
const CHUNK: usize = 1 << 20;

/// 4KiB 정렬된 버퍼. `Vec<u8>`은 정렬을 보장하지 않으므로 직접 할당한다.
struct Aligned {
    ptr: *mut u8,
    layout: Layout,
}
impl Aligned {
    fn new(len: usize) -> Self {
        let layout = Layout::from_size_align(len, PAGE).unwrap();
        // SAFETY: layout 크기는 0이 아니다.
        let ptr = unsafe { alloc(layout) };
        assert!(!ptr.is_null());
        Aligned { ptr, layout }
    }
    fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: ptr은 layout.size() 바이트의 유효한 할당이다.
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.layout.size()) }
    }
}
impl Drop for Aligned {
    fn drop(&mut self) {
        // SAFETY: new에서 같은 layout으로 할당했다.
        unsafe { dealloc(self.ptr, self.layout) }
    }
}

fn main() -> io::Result<()> {
    let path = make_file("direct.bin", SIZE)?;

    // 1) 일반 read: 캐시를 채운다
    let mut f = File::open(&path)?;
    evict(&f)?;
    timed("일반 read 64MiB (cold)", || -> io::Result<()> {
        let mut buf = vec![0u8; CHUNK];
        while f.read(&mut buf)? > 0 {}
        Ok(())
    })?;
    let (r, t) = resident_pages(&f)?;
    println!("  → 캐시 상주  {}", bar(r, t));

    // 2) O_DIRECT read: 캐시를 우회한다
    evict(&f)?;
    let d = match OpenOptions::new().read(true).custom_flags(libc::O_DIRECT).open(&path) {
        Ok(d) => d,
        Err(e) => {
            println!("O_DIRECT open 실패: {e} (이 파일시스템은 지원하지 않을 수 있음)");
            return Ok(());
        }
    };
    let mut buf = Aligned::new(CHUNK);
    timed("O_DIRECT read 64MiB (cold)", || -> io::Result<()> {
        let mut off = 0u64;
        while (off as usize) < SIZE {
            d.read_exact_at(buf.as_mut_slice(), off)?;
            off += CHUNK as u64;
        }
        Ok(())
    })?;
    let (r, t) = resident_pages(&f)?;
    println!("  → 캐시 상주  {}  (우회했으므로 거의 0)", bar(r, t));

    // 3) 정렬을 어기면 EINVAL
    let mut small = [0u8; 100]; // 길이가 512의 배수가 아님
    match d.read_at(&mut small, 0) {
        Err(e) => println!("정렬 위반 read → {e} (errno={:?})", e.raw_os_error()),
        Ok(n) => println!("뜻밖의 성공 {n}바이트 (이 디바이스는 정렬 요구가 느슨함)"),
    }
    Ok(())
}
