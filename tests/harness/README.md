# The harnesses

Development instruments: encoders, decoders, and the measurement programs a lane
needs to answer a question about a number. None of this ships, and the gate's
fuzz step runs `src/bin/fuzz.rs` rather than anything here.

## Measuring an allocation: read `VmPeak`, not `VmRSS`

A `Vec::with_capacity` over 128 kB is served by `mmap`, and the pages are not
touched until they are written. An untouched reservation costs nothing in RSS, so
`VmRSS` and `VmHWM` both stay flat while the reservation is real and sized by the
file being parsed. Measuring allocation with RSS reads as "nothing was reserved"
on exactly the allocations worth finding.

Read `VmPeak` (peak virtual size) from `/proc/self/status`, which moves the moment
the reservation is made. Read `VmRSS` only to tell a reservation apart from an
allocation that was actually filled in: a `Vec` that was pushed into shows up in
both, one that was only sized shows up in `VmPeak` alone.

Measured on rustc/cargo 1.100.1 (20ddd0171 2026-11-25), debug build, unoptimised
- the numbers are allocation sizes, not speeds:

- `stco` entry count patched to 10,000,000 in a 2,503-byte mp4: `VmPeak` 3,468 kB
  -> 81,596 kB across the `with_capacity` line (+78,128 kB = 80,000,000 bytes,
  10,000,000 x 8), `VmRSS` 2,148 kB -> 2,152 kB, and the next entry read refused
  the file. The reservation came first and left no trace in RSS.
- the same file's sample sizes summing to 40,000,000: `VmPeak` +39,064 kB,
  `VmRSS` flat.

The consequence for a reader that sizes a `Vec` from a field: the cost of the
reservation is invisible in RSS, so a bound that is missing looks harmless in
every profile that measures RSS. And a request larger than the address space does
not show up as a slow path at all - `alloc` returns null, `handle_alloc_error`
aborts the process, and the message is `memory allocation of <n> bytes failed`.
