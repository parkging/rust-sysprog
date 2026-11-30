# 01. 프로세스

`fork`, `wait`, 좀비, `exec`, `Command`, `posix_spawn`으로 **프로세스가 만들어지고 사라지는 과정**을 봅니다.

| 예제 | 개념 | 관련 syscall | 관찰 명령 |
|---|---|---|---|
| `fork_wait` | 주소공간 복제(COW), 반환값 분기, 종료 상태 회수 | `clone`, `wait4`, `exit_group` | `strace -f -e trace=clone,clone3,wait4` |
| `zombie` | 종료됐지만 회수되지 않은 상태(Z) | `wait4` | `/proc/<pid>/stat`, `ps -o stat` |
| `exec_demo` | 프로세스 이미지 교체(pid 유지) | `execve` | `strace -f -e trace=execve` |
| `command` | 표준 라이브러리의 프로세스 실행, 파이프 | `clone3`, `execve`, `pipe2` | `strace -f -e trace=clone3,execve,pipe2` |
| `posix_spawn` | fork+exec를 한 번에, 주소공간 복사 회피 | `clone3(CLONE_VM\|CLONE_VFORK)` | `strace -f -e trace=clone3,execve` |

## 실행

```bash
cargo run -p process --bin fork_wait
strace -f -e trace=clone,clone3,wait4,exit_group ./target/debug/fork_wait
```

## 커널에서는

- `fork` → `clone` → `kernel_clone` → `copy_process`: 새 `task_struct`를 만들고 `mm_struct`의 페이지 테이블을 복제합니다. 페이지는 읽기 전용으로 표시해 두었다가 **쓰기 시 페이지 폴트로 복제(COW)** 합니다.
- `exec` → `execve` → `bprm_execve`: 기존 `mm_struct`를 버리고 새 ELF를 매핑합니다. pid와 열린 fd(`O_CLOEXEC` 제외)는 유지됩니다.
- 종료 → `do_exit`: 메모리와 fd를 반납하고 `task_struct`는 좀비로 남습니다. 부모의 `wait4`가 `release_task`로 최종 해제합니다.

## 관찰 결과 요약

| 호출 방식 | `clone` 플래그 | 의미 |
|---|---|---|
| `fork` (glibc) | `CLONE_CHILD_CLEARTID\|CLONE_CHILD_SETTID\|SIGCHLD` | `CLONE_VM` 없음 → 주소공간(페이지 테이블)을 복제하고 COW |
| `posix_spawn`, `Command` | `CLONE_VM\|CLONE_VFORK\|CLONE_CLEAR_SIGHAND` | 부모 주소공간을 빌려 쓰고, 자식이 exec할 때까지 부모를 멈춤 |

메모리를 많이 쓰는 프로세스일수록 fork의 페이지 테이블 복제 비용이 커집니다. 그래서 "새 프로그램 실행"이 목적이면 `Command`나 `posix_spawn`이 유리합니다.

`command`의 `strace`에서는 `execve`가 `$PATH`의 디렉터리를 하나씩 시도하며 `ENOENT`를 반복하는 것도 보입니다. `Command::new("uname")`이 PATH를 검색(`execvp` 방식)하기 때문입니다.

## 실험 과제

1. `fork_wait`에서 `counter` 대신 큰 `Vec`(예: 1GB)을 만들고, 자식에서 일부만 쓸 때 `/proc/<pid>/smaps`의 `Private_Dirty`와 `Shared_Clean`이 어떻게 달라지는지 보세요. (COW 확인, 03단계 예고)
2. `zombie`에서 `waitpid`를 빼고 부모가 `sleep(60)` 하는 동안 `ps -o pid,ppid,stat,comm`으로 `Z` 상태와 `<defunct>`를 확인하세요. 부모가 종료하면 좀비가 어떻게 되는지도 보세요(init이 입양해서 회수).
3. `exec_demo`에서 `fork` 없이 바로 `execvp`를 부르면 어떻게 되는지 확인하세요. 부모 코드가 실행되지 않습니다.
4. `strace -c`로 `fork_wait`와 `posix_spawn`의 syscall 개수를 비교하세요.
