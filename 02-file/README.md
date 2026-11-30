# 02. 파일

**fd와 offset, 페이지 캐시, writeback, readahead, 제로카피**를 코드로 확인합니다. 이후 메모리(03), mmap(04), 튜닝(12) 단계의 기반이 되는 단계입니다.

실험 파일은 워크스페이스의 `target/lab/`(git 무시)에 만들어집니다. `/tmp`는 tmpfs일 수 있어 페이지 캐시와 `O_DIRECT` 실험에 맞지 않기 때문입니다. 공용 도우미는 `src/lib.rs`에 있습니다(`evict`, `resident_pages`, `meminfo_kb`, `timed`).

| 예제 | 개념 | 관련 syscall | 관찰 명령 |
|---|---|---|---|
| `fd_basics` | fd 테이블 vs open file description, offset 공유(dup, fork) | `openat`, `dup`, `lseek`, `read` | `cat /proc/<pid>/fdinfo/<fd>` |
| `pread_pwrite` | offset 인자 I/O, 락 없는 동시 접근 | `pread64`, `pwrite64` | `strace -f -e trace=pread64,pwrite64` |
| `buffered_io` | 유저 버퍼와 syscall 횟수 | `write` | `strace -c -e trace=write` |
| `page_cache` | 캐시 hit/miss 시간 차이 | `read`, `fadvise64` | `grep Cached /proc/meminfo`, `iostat -x 1` |
| `mincore_demo` | 파일의 캐시 상주 페이지 조사 | `mmap`, `mincore` | `fincore <파일>` |
| `fadvise_demo` | 접근 패턴 힌트 (`WILLNEED`, `DONTNEED`) | `fadvise64` | `strace -e trace=fadvise64` |
| `readahead` | 순차 읽기 선읽기의 효과 | `fadvise64`, `pread64` | `cat /sys/block/<dev>/queue/read_ahead_kb` |
| `fsync_dirty` | 더티 페이지와 내구성 | `fsync`, `fdatasync`, `sync_file_range` | `watch grep -E 'Dirty\|Writeback' /proc/meminfo` |
| `direct_io` | 페이지 캐시 우회와 정렬 요건 | `openat(O_DIRECT)` | `mincore`로 상주 확인 |
| `sparse_copy` | sparse 파일, 블록 예약, 제로카피 복사 | `ftruncate`, `fallocate`, `copy_file_range`, `sendfile` | `ls -ls`, `strace -c` |

## 실행

```bash
cargo run -p file --bin page_cache
strace -c -e trace=read,write,copy_file_range,sendfile ./target/debug/sparse_copy
```

## 이 머신에서 관찰한 값 (SSD, ext4)

값은 환경마다 다르므로 **비율과 방향**에 주목하세요.

| 관찰 | 결과 | 의미 |
|---|---|---|
| `open` 두 번 vs `dup` vs `fork` | offset이 독립 / 공유 / 공유 | offset은 fd가 아니라 커널의 `struct file`에 있다 |
| `write` 1바이트 × 20만 | 언버퍼드 약 390ms, `BufWriter` 약 6ms | syscall 횟수가 20만 → 약 25로 줄어든다 |
| 256MiB 읽기 | cold 약 144ms, warm 약 33ms | 캐시 hit는 메모리 복사만 한다 |
| 64MiB 중 25% 읽기 후 상주 | 38% | readahead가 읽은 것보다 더 올린다 |
| `WILLNEED` 요청 50% | 상주 12% | 힌트는 보장이 아니고 한 번에 올리는 양에 상한이 있다 |
| 4KiB 순차 읽기 | readahead ON 약 48ms, OFF 약 703ms | 약 15배 차이 |
| 64MiB `write` 직후 Dirty | 22 → 86MiB 증가, fsync 후 22MiB | `write`는 캐시까지만 간다 |
| `O_DIRECT` 읽기 후 캐시 상주 | 0% (일반 read는 100%) | 페이지 캐시 우회 |
| 정렬 안 맞는 `O_DIRECT` read | `EINVAL` | 버퍼, 길이, offset 정렬 필요 |
| sparse 256MiB에 4KiB 쓰기 | 논리 256MiB, 실제 4KiB | 구멍은 블록을 쓰지 않는다 |
| 64MiB 복사 syscall 수 | read/write 루프 약 140회, `copy_file_range`, `sendfile` 각 1회 | 유저 공간을 거치지 않는다 |

## 커널에서는

- `read` → `vfs_read` → (페이지 캐시) `filemap_read`: 캐시에 있으면 복사만, 없으면 `readahead`로 디바이스 I/O를 낸 뒤 대기합니다.
- `write` → `generic_perform_write`: 캐시 페이지를 더티로 표시하고 반환합니다. 디스크로는 flusher 스레드가 `dirty_expire_centisecs` 등 조건에 따라 내립니다.
- `fsync` → `vfs_fsync_range`: 해당 파일의 더티 페이지를 쓰고 저널(ext4)까지 커밋한 뒤 반환합니다.
- `O_DIRECT` → `iomap_dio_rw` 등: 캐시를 거치지 않고 유저 버퍼를 블록 레이어로 직접 보냅니다.

## 실험 과제

1. `page_cache`를 실행하는 동안 옆 터미널에서 `watch -n0.5 'grep -E "^(Cached|Dirty)" /proc/meminfo'`로 숫자가 움직이는 것을 보세요.
2. `readahead`에서 파일 크기를 늘리거나 `read_ahead_kb`를 바꿔(루트 필요) 시간 변화를 비교해 보세요. 단, 시스템 설정을 바꾸는 작업이라 원래 값을 기록해 두고 복구하세요.
3. `fsync_dirty`에서 `fsync`를 빼고 곧바로 프로세스를 종료한 뒤 `sync` 전에 `Dirty`가 어떻게 줄어드는지 보세요. (`vm.dirty_expire_centisecs`는 03.5단계에서 다룹니다.)
4. `mincore_demo`로 만든 파일을 `fincore target/lab/mincore.bin`으로 조회해 결과가 같은지 확인하세요.
5. `fd_basics`에서 `O_APPEND`로 연 fd 두 개가 번갈아 쓰면 offset이 어떻게 되는지 확인하세요.
