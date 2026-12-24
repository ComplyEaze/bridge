- A listing too large for Bridge to hold (over 64 MiB) no longer names a snapshot on its first
  page: `snapshot` has no `id`. Passing that name with the next page was always refused. Asked for
  without one, each later page reads the list from Tally again, as before (#2774).
