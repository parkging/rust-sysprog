//! 03.5-4 `fincore`/`vmtouch` 직접 구현
//!
//! 파일마다 **페이지 캐시에 올라온 양**을 보여 준다. `mincore`로 구현하며, util-linux의 `fincore`와 같은 결과여야 한다.
//! 서비스 시작 전에 캐시를 데워 둘 때(`WILLNEED`), 배포 후 캐시가 비었는지 점검할 때 유용하다.
//!
//! 사용법: `fincore_clone [파일...]`  (인자가 없으면 `target/lab/` 의 파일들)
//! 비교:   `fincore <파일>`

use file::resident_pages;
use std::fs::{self, File};
use std::path::PathBuf;

fn main() {
    let mut paths: Vec<PathBuf> = std::env::args().skip(1).map(PathBuf::from).collect();
    if paths.is_empty() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/lab");
        if let Ok(rd) = fs::read_dir(dir) {
            paths = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
            paths.sort();
        }
    }
    println!("{:>12} {:>12} {:>6}  파일", "상주(KiB)", "크기(KiB)", "비율");
    let (mut tr, mut tt) = (0usize, 0usize);
    for p in &paths {
        match File::open(p).and_then(|f| resident_pages(&f)) {
            Ok((r, t)) => {
                tr += r;
                tt += t;
                let pct = if t == 0 { 0.0 } else { r as f64 * 100.0 / t as f64 };
                println!("{:>12} {:>12} {:>5.0}%  {}", r * 4, t * 4, pct, p.file_name().unwrap().to_string_lossy());
            }
            Err(e) => println!("{:>12} {:>12} {:>6}  {} ({e})", "-", "-", "-", p.display()),
        }
    }
    println!("{:>12} {:>12}         합계", tr * 4, tt * 4);
}
