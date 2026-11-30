//! 02-10 sparse 파일, `fallocate`, 대용량 파일, `sendfile`/`splice`/`copy_file_range`
//!
//! [sparse] `ftruncate`로 크기만 늘리면 **블록이 할당되지 않은 구멍(hole)** 이 생긴다.
//!   `st_size`(논리 크기)와 `st_blocks*512`(실제 할당)가 다르다. 구멍을 읽으면 0이 나온다.
//! [fallocate] 실제 블록을 미리 예약한다. 나중에 ENOSPC 걱정 없이 쓰고, 단편화를 줄인다.
//! [대용량 파일] 64비트 `off_t`가 기본인 요즘 환경(Rust의 std는 항상 64비트)에서는 2GiB 한계가 없다.
//! [제로카피 복사] 일반 복사는 커널→유저→커널로 두 번 복사한다. 아래는 유저 공간을 거치지 않는다.
//!   - `copy_file_range` : 파일→파일 (같은 FS면 reflink 등 더 최적화될 수 있음)
//!   - `sendfile`        : 파일→소켓/파일
//!   - `splice`          : 파이프를 매개로 fd→fd
//!
//! 확인: `strace -c ./target/debug/sparse_copy`, `ls -ls target/lab/sparse.bin` (맨 앞 열이 실제 할당 KiB)

use file::{lab_path, timed};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;

const SIZE: u64 = 256 << 20;

fn report(label: &str, f: &File) -> io::Result<()> {
    let m = f.metadata()?;
    println!("{label:<22} 논리 크기={:>8} KiB  실제 할당={:>8} KiB", m.len() >> 10, m.blocks() * 512 >> 10);
    Ok(())
}

fn main() -> io::Result<()> {
    // 1) sparse: 크기만 늘림
    let sparse = lab_path("sparse.bin");
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&sparse)?;
    f.set_len(SIZE)?; // ftruncate
    report("ftruncate 직후", &f)?;

    // 중간에 4KiB만 쓴다 → 그 페이지만 할당
    use std::os::unix::fs::FileExt;
    f.write_at(&[1u8; 4096], SIZE / 2)?;
    f.sync_all()?;
    report("4KiB 쓴 뒤", &f)?;

    // 구멍을 읽으면 0
    let mut z = [9u8; 8];
    f.read_exact_at(&mut z, 100)?;
    println!("구멍에서 읽은 값 = {z:?} (0으로 채워져 나옴)");

    // 2) fallocate: 실제 블록 예약
    let alloc = lab_path("fallocate.bin");
    let g = OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&alloc)?;
    // SAFETY: 유효한 fd이고 mode 0은 기본 할당이다.
    let rc = unsafe { libc::fallocate(g.as_raw_fd(), 0, 0, SIZE as i64) };
    if rc != 0 {
        println!("fallocate 실패: {}", io::Error::last_os_error());
    }
    report("fallocate 직후", &g)?;

    // 3) 복사 방식 비교 (64MiB)
    let src_path = file::make_file("copy_src.bin", 64 << 20)?;
    let src = File::open(&src_path)?;

    // 3-a) read/write 루프 (유저 공간 경유)
    let dst = File::create(lab_path("copy_rw.bin"))?;
    timed("read/write 루프", || -> io::Result<()> {
        let (mut s, mut d) = (&src, &dst);
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = s.read(&mut buf)?;
            if n == 0 { return Ok(()); }
            d.write_all(&buf[..n])?;
        }
    })?;

    // 3-b) copy_file_range
    let src = File::open(&src_path)?;
    let dst = File::create(lab_path("copy_cfr.bin"))?;
    timed("copy_file_range", || -> io::Result<()> {
        let mut left = 64usize << 20;
        while left > 0 {
            // SAFETY: 유효한 두 fd. offset 포인터에 NULL을 주면 각 fd의 현재 offset을 쓴다.
            let n = unsafe { libc::copy_file_range(src.as_raw_fd(), std::ptr::null_mut(), dst.as_raw_fd(), std::ptr::null_mut(), left, 0) };
            if n < 0 { return Err(io::Error::last_os_error()); }
            if n == 0 { break; }
            left -= n as usize;
        }
        Ok(())
    })?;

    // 3-c) sendfile (파일→파일. 리눅스 2.6.33부터 출력이 일반 파일이어도 동작)
    let src = File::open(&src_path)?;
    let dst = File::create(lab_path("copy_sendfile.bin"))?;
    timed("sendfile", || -> io::Result<()> {
        let mut left = 64usize << 20;
        while left > 0 {
            // SAFETY: 유효한 두 fd.
            let n = unsafe { libc::sendfile(dst.as_raw_fd(), src.as_raw_fd(), std::ptr::null_mut(), left) };
            if n < 0 { return Err(io::Error::last_os_error()); }
            if n == 0 { break; }
            left -= n as usize;
        }
        Ok(())
    })?;

    println!("`strace -c` 에서 read/write 횟수 vs copy_file_range/sendfile 횟수를 비교해 보세요.");
    Ok(())
}
