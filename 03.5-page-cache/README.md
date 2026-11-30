# 03.5. 페이지 캐시와 메모리 관리 종합

02(파일)와 03(메모리)에서 본 것을 묶어 한 질문에 답하는 단계입니다. **"이 시스템의 메모리는 어디에 쓰이고 있고, 부족해지면 무엇이 먼저 사라지나?"** 이 단계의 도구는 12단계(튜닝)와 15단계(방법론)에서 실험 도구로 다시 씁니다.

`02-file`, `03-memory`의 공용 도우미를 가져다 씁니다.

| 예제 | 개념 | 관련 파일/syscall | 관찰 명령 |
|---|---|---|---|
| `meminfo_monitor` | `/proc/meminfo`, `/proc/vmstat` 모니터 | `/proc/meminfo`, `/proc/vmstat` | `vmstat 1`, `free -m` |
| `lru_observe` | 스캔이 핫 데이터를 쓸어내는가 (LRU, MGLRU) | `read`, `mincore` | `systemd-run --user --scope -p MemoryHigh=300M` |
| `dirty_tuning` | 더티 페이지와 `vm.dirty_*` | `write`, `fsync` | `grep -E 'Dirty\|Writeback' /proc/meminfo` |
| `fincore_clone` | 파일별 캐시 상주량 (`fincore` 구현) | `mmap`, `mincore` | `fincore <파일>` |
| `pagemap` | 가상 주소 → 물리 프레임, 페이지 상태 비트 | `/proc/self/pagemap` | `sudo`로 실행하면 PFN도 보임 |

## 실행

```bash
cargo run -p page-cache --bin meminfo_monitor
# 회수가 일어나야 보이는 실험은 cgroup 한도 안에서
systemd-run --user --scope -p MemoryHigh=300M ./target/debug/lru_observe
```

## 이 머신에서 관찰한 값

값은 환경마다 다르므로 **방향**에 주목하세요.

### `lru_observe`: 읽은 횟수가 아니라 "최근에 접근됐는가"

`MemoryHigh=300M` cgroup 안에서 핫 파일 128MiB, 스캔 파일 768MiB로 실험했습니다.

| 실험 | 핫 파일 상주 (스캔 후) | 스캔 파일 상주 |
|---|---|---|
| 1) 핫 파일을 두 번 읽은 뒤 스캔 | **0%** (전부 쫓겨남) | 39% |
| 2) 스캔 도중에도 핫 파일을 계속 읽기 | **100%** | 22% |

처음에는 "두 번 읽으면 active 리스트로 승격되어 보호된다"고 설명하려 했지만 **이 커널에서는 그렇지 않았습니다.** 이 머신은 MGLRU(`/sys/kernel/mm/lru_gen/enabled`=`0x0007`)를 쓰고, MGLRU는 페이지를 2개 리스트가 아닌 **세대(generation)** 로 관리합니다. `meminfo`의 `Active(file)`/`Inactive(file)`은 세대에서 유도한 근사값이라, 두 번째 읽기에서 `Active(file)`이 늘지 않았습니다. 보호받는 기준은 읽은 횟수가 아니라 **회수 시점 근처에서 최근에 접근됐는지**였습니다.

실무 의미: 한 번 데워 두고 쉬는 캐시는 큰 스캔(백업, 배치)에 쓸려 갈 수 있습니다. 캐시를 지키려면 접근을 이어 가거나, 스캔 쪽에 `fadvise(DONTNEED)`/`O_DIRECT`를 쓰거나, cgroup으로 스캔 작업의 메모리를 따로 제한하는 방법이 있습니다.

### `dirty_tuning`: 이 SSD에서는 스로틀링이 거의 안 보입니다

| 환경 | 속도 | write 최대 지연 | 10ms 초과 | Dirty 최대 |
|---|---|---|---|---|
| 호스트 전체, 1GiB 쓰기 | 약 1950MiB/s | 9.7ms | 0회 | 354MiB |
| `MemoryHigh=200M` cgroup | 약 3220MiB/s | 29.1ms | 2회 | 194MiB |

기본값(`dirty_background_ratio=10`, `dirty_ratio=20`)에서는 디스크가 빨라 더티 한도에 거의 닿지 않았습니다. 스로틀링을 직접 보려면 `sudo sysctl vm.dirty_background_ratio=1 vm.dirty_ratio=2`처럼 한도를 낮추거나 느린 디바이스에서 실험해야 합니다(실험 후 반드시 원래 값으로 복구). 이 부분은 아직 실험하지 않았습니다.

### `pagemap`: 상태 비트가 보여 주는 것

| 상황 | present | exclusive | file/shared |
|---|---|---|---|
| 익명 페이지, 쓰기 전 | 0 | 0 | 0 |
| 쓴 뒤 | 1 | 1 | 0 |
| 읽기만 한 익명 페이지 | 1 | 0 | 0 |
| `fork` 후 자식 시점(공유 중) | 1 | 0 | 0 |
| 자식이 쓴 뒤(COW 복제) | 1 | 1 | 0 |
| 파일 매핑 접근 후 | 1 | 1 | 1 |

PFN(물리 프레임 번호)은 권한이 없으면 가려져서 이 표에는 넣지 못했습니다. 읽기만 한 페이지가 공용 zero page를 가리킨다는 것은 **추정**이며 root로 PFN을 비교해야 확인됩니다.

### `fincore_clone`
`util-linux`의 `fincore`와 값이 일치합니다(예: 256MiB 파일 중 `206M`, `52736 pages` = 210944 KiB).

## 커널에서는

- 페이지 캐시: `address_space`의 xarray에 `folio`로 저장됩니다. `read`는 `filemap_read`, `mmap` 접근은 `filemap_fault`가 여기서 찾습니다.
- 회수와 LRU: `shrink_node` → (MGLRU면) `lru_gen_*`의 세대 에이징, 아니면 active/inactive 리스트 `shrink_active_list`/`shrink_inactive_list`.
- 더티 제어: `balance_dirty_pages`가 더티 양과 쓰기 속도를 보고 쓰는 프로세스를 `io_schedule_timeout`으로 재웁니다.
- `pagemap`: `pagemap_read`가 페이지 테이블(`pte`)을 순회해 비트를 만듭니다.

## 실험 과제

1. `meminfo_monitor`를 켜 둔 채 옆 터미널에서 `dd if=/dev/zero of=target/lab/big bs=1M count=2048`과 `cat 큰파일 > /dev/null`을 실행해 어떤 열이 변하는지 보세요.
2. `lru_observe`의 스캔 파일 크기와 `MemoryHigh` 값을 바꿔 핫 파일이 살아남는 경계를 찾아보세요.
3. `lru_observe` 실험 2에서 스캔 조각(`chunk`) 사이의 핫 파일 접근 빈도를 줄이면 언제부터 쫓겨나는지 보세요.
4. (root) `dirty_tuning`을 `vm.dirty_ratio=2`로 낮춘 뒤 다시 실행해 write 지연이 어떻게 달라지는지 비교하세요. 끝나면 원래 값으로 복구하세요.
5. (root) `pagemap`을 `sudo`로 실행해 읽기만 한 익명 페이지들의 PFN이 같은지 확인하세요.
6. `fincore_clone`과 `fincore`를 `page_cache`, `lru_observe` 실행 전후에 비교하세요.
