# codex-process-hardening

`pre_main_hardening()` hardens the current process; call it before `main()` with `#[ctor::ctor]`:

- Linux and Android: marks the process non-dumpable (no ptrace attach), sets the core file size limit to 0, removes `LD_*` environment variables
- macOS: denies debugger attach (`PT_DENY_ATTACH`), sets the core file size limit to 0, removes `DYLD_*` environment variables
- FreeBSD and OpenBSD: sets the core file size limit to 0, removes `LD_*` environment variables

If a step fails, the process prints the error and exits with 5 (`prctl`), 6 (`ptrace`) or 7 (`setrlimit`).

On Linux, `disable_process_dumping()` does the non-dumpable step alone and returns the error.
