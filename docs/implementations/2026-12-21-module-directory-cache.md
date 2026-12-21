# Directory listings during module loading

Exact-case module lookup now reads each traversed directory path once per
entry graph and retains its on-disk names as `OsString` values. Later imports
reuse that listing, including the filenames in a shared directory and the
names of intermediate directories. Each entry in a multi-file `efe check`
invocation starts a fresh graph and cache.

The cache preserves case checks on case-insensitive filesystems, the `std`
reservation, and dependency discovery and initialization order. A listing
retains the names seen before an iteration error. A lookup missing from that
prefix reports the original read error, while a lookup found in that prefix
can still continue. A directory that could not be opened still reports a
module lookup error at the import.

The cache test resolves sibling files through three directory levels and
checks that all subsequent lookups reuse the same three listings. It adds
files after the first lookup and confirms that a fresh cache can see them.
The CLI test checks case mismatches in a directory component and in a filename
after a successful import has populated the cache.
