//! 02-5 `mincore`로 캐시 상주 페이지 확인
//!
//! `mincore(addr, len, vec)`는 매핑된 범위의 각 페이지가 **물리 메모리(페이지 캐시)에 있는지**를 알려 준다.
//! `fincore`/`vmtouch` 같은 도구의 원리다. 매핑만 하고 내용에 접근하지 않으므로 조사하는 행위가
//! 캐시 상태를 바꾸지 않는다.
//!
//! 확인: `fincore target/lab/mincore.bin` (util-linux)와 결과 비교

use file::{bar, make_file, resident_pages};
use std::fs::File;
use std::io::Read;

const SIZE: usize = 64 << 20;

fn main() -> std::io::Result<()> {
    let path = make_file("mincore.bin", SIZE)?;
    let mut f = File::open(&path)?;

    file::evict(&f)?;
    let (r, t) = resident_pages(&f)?;
    println!("evict 직후      {}", bar(r, t));

    // 앞쪽 25%만 읽는다
    let mut buf = vec![0u8; SIZE / 4];
    f.read_exact(&mut buf)?;
    let (r, t) = resident_pages(&f)?;
    println!("앞 25% 읽은 뒤  {}  (readahead 때문에 더 올라올 수 있음)", bar(r, t));

    // 나머지 전부 읽는다
    let mut rest = Vec::new();
    f.read_to_end(&mut rest)?;
    let (r, t) = resident_pages(&f)?;
    println!("전부 읽은 뒤    {}", bar(r, t));
    Ok(())
}
