# Doc changes for group "procs" (branch claude/fix-procs)

## docs/WORKAROUNDS.md: append to the pty host row (W48)

The pty host client queues writes to a writer thread (a full socket buffer never blocks the main thread). `restartPtyHost` starts a new host without an exit event and without counting a crash; crashes are capped at 6 restarts, like upstream. Pending calls the renderer cancels send `PromiseCancel` to the host. onPtyHostStart fires after every replacement, also when a call already started it.

## docs/WORKAROUNDS.md: append to the MessagePort broker row (W50)

Socket names are `<pid>-<8 hex>.sock`. On the first `open` per process, sockets in the chosen dir whose pid is dead are deleted. Limit: one sweep per process, only in the first dir used.

## docs/WORKAROUNDS.md: append to the extensionHostStarter row

Kill uses a lock-guarded "exited" flag set after `waitid(WNOWAIT)` and before the child is reaped, so SIGTERM never reaches a recycled pid.
