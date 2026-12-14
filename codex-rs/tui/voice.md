# Voice when the desktop locks

The TUI ends a voice call when the OS session locks, also while the call is
connecting or retrying. A screen saver alone does not end it. After unlocking,
run `/voice` to start a new call.

On Linux the lock is the one the desktop reports to logind. KDE Plasma can
report it while its screen saver can still be dismissed without a password, so
voice may stop at the start of that grace period.

In a headless terminal, or with a locker that never reports a lock, run
`/voice` to end the call before leaving.
