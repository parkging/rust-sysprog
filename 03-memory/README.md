# 03. 메모리

프로세스 메모리를 **`/proc`으로 읽고, 폴트와 할당을 관찰하고, 회수와 OOM까지** 봅니다. 공용 도우미는 `src/lib.rs`에 있습니다(`/proc/meminfo`, `status`, `vmstat`, `smaps_rollup` 파서, `mmap_anon`, `touch`).

| 예제 | 개념 | 관련 syscall/파일 | 관찰 명령 |
|---|---|---|---|
| `smaps_parser` | VSZ, RSS, PSS, Private/Shared, Clean/Dirty | `mmap`, `/proc/self/smaps_rollup` | `pmap -x <pid>` |
| `layout_aslr` | 코드/데이터/힙/mmap/스택 배치, ASLR | `/proc/self/maps` | `setarch -R ./layout_aslr` (ASLR 끄기) |
| `page_faults` | demand paging, minor vs major fault | `mmap`, `getrusage` | `perf stat -e page-faults,major-faults` |
| `allocator` | 할당기의 `brk` vs `mmap` | `brk`, `mmap`, `munmap` | `strace -e trace=brk,mmap,munmap` |
| `mlock_demo` | 물리 메모리 고정, `RLIMIT_MEMLOCK` | `mlock`, `munlock` | `grep VmLck /proc/self/status` |
| `cow` | fork 후 copy-on-write | `clone`, 페이지 폴트 | `/proc/<pid>/smaps_rollup` |
| `memory_pressure` | 회수, 스왑, `swappiness` | `/proc/vmstat`, cgroup `memory.stat` | `systemd-run --user --scope -p MemoryHigh=256M` |
| `oom` / `oom_victim` | OOM killer, `oom_score_adj`, cgroup OOM | `/proc/<pid>/oom_score` | `journalctl -k \| grep -i killed` |

## 실행

```bash
cargo run -p memory --bin smaps_parser
# 메모리 압박은 반드시 cgroup 한도 안에서 (호스트 보호)
systemd-run --user --scope -p MemoryHigh=256M ./target/debug/memory_pressure 512
systemd-run --user --scope -p MemoryMax=200M -p MemorySwapMax=0 ./target/debug/oom_victim
```

`oom_victim`은 자기 cgroup에 `memory.max`가 없으면 **실행을 거부**합니다. 한도 없이 OOM을 일으키면 시스템 전체가 영향을 받을 수 있기 때문입니다.

## 이 머신에서 관찰한 값

값은 환경마다 다르므로 **방향과 비율**에 주목하세요.

| 관찰 | 결과 | 의미 |
|---|---|---|
| `mmap` 256MiB 직후 | VSZ +256MiB, RSS 변화 없음 | 주소 공간만 예약. 물리 메모리는 쓸 때 할당 |
| 절반을 쓴 뒤 | RSS +128MiB, Private_Dirty +128MiB | 쓴 페이지만 올라온다 |
| 익명 256MiB 첫 접근 | minor fault 65536개(페이지 수와 같음), 약 3.15µs/폴트 | 페이지마다 폴트가 한 번씩 난다 |
| 같은 영역 재접근 | 폴트 0, 약 3.6ms | 이미 매핑되어 있다 |
| 파일 64MiB 첫 접근 | major fault 1회, minor 435회 | readahead가 한 번에 많이 올린다 |
| 작은 할당 1000×1KiB | program break +924KiB | `brk`로 힙 확장 |
| 큰 할당 64MiB | break 변화 없음, RSS +64MiB, 해제 시 즉시 RSS 복귀 | `mmap` 영역이라 `munmap`으로 바로 반납 |
| `mlock` 1MiB / 64MiB | 성공 / `ENOMEM` | `RLIMIT_MEMLOCK`이 8MiB라서 |
| `fork` 직후 자식 | Rss 256MiB지만 Pss 128MiB, Shared_Dirty 256MiB | 부모와 물리 페이지를 공유해서 절반씩 계산 |
| 자식이 절반을 쓴 뒤 | Private_Dirty 128MiB, Shared_Dirty 128MiB | 쓴 페이지만 복제됨 (COW) |
| `MemoryHigh=256M`에서 512MiB 할당 | current 255MiB에 고정, swap 9→258MiB, high 이벤트 636회 | 한도에서 회수가 일어나 스왑으로 내려간다 |
| `MemoryMax=200M`에서 `oom_victim` | 192MiB 확보 후 SIGKILL(종료 코드 137) | cgroup 안에서 OOM kill |
| `adj=500` 후 `oom_score` | 1000(상한) | 희생 우선순위 상승. 낮추는 것은 `CAP_SYS_RESOURCE` 필요 |

**확인하지 못한 관찰**: 이 머신에서는 `sleep` 같은 작은 프로세스도 `oom_score`가 666으로 나옵니다. 원인은 확인하지 못했습니다. 점수의 절대값보다 **adj 변경에 따른 변화**를 보는 용도로 쓰세요.

## 커널에서는

- 페이지 폴트: `handle_mm_fault` → 익명이면 `do_anonymous_page`(0 페이지 할당), 파일이면 `do_read_fault`(페이지 캐시 조회), 쓰기 보호면 `do_wp_page`(COW 복제).
- `brk`/`mmap`: `mm_struct`의 VMA(`vm_area_struct`)를 추가하거나 늘립니다. 이때는 물리 메모리를 건드리지 않습니다.
- 회수: `kswapd`가 백그라운드로, 부족하면 할당하던 프로세스가 직접(`direct reclaim`) 비활성 LRU부터 `shrink_*`로 회수합니다. cgroup은 `memory.high`를 넘으면 그 cgroup만 회수하고 스로틀링합니다.
- OOM: 회수가 실패하면 `out_of_memory` → `oom_badness`로 점수를 계산해 희생자를 `SIGKILL`.

## 실험 과제

1. `layout_aslr`을 3번 실행해 어느 영역의 주소가 바뀌는지, `setarch -R`로 실행하면 어떻게 되는지 비교하세요.
2. `page_faults`를 `perf stat -e page-faults,major-faults`로 실행해 `getrusage` 값과 같은지 확인하세요.
3. `allocator`에서 `MALLOC_MMAP_THRESHOLD_`(환경 변수)를 바꿔 어느 크기부터 `mmap`으로 처리되는지 확인하세요.
4. `cow`에서 자식이 쓰는 비율을 25%, 75%로 바꿔 Private_Dirty와 시간을 비교하세요.
5. `memory_pressure`를 `MemorySwapMax=0`을 붙여 실행하면 어떻게 되는지(스왑 없이 high를 넘을 때) 확인하세요.
6. `oom_victim`을 돌린 뒤 `journalctl -k | grep -i killed`로 커널 로그에서 OOM 기록을 찾아보세요.
