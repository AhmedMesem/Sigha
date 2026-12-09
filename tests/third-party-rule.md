# The rule about copied-in code, and how it was settled

Recorded 2026-12-10. The question is closed; this file keeps the answer and the
two statements that disagreed, so the next lane does not have to reopen it.

## The rule, as the owner stated it

Stated 2026-12-09: any learning method is allowed as long as the product comes
out better and competitive. Reading a public implementation to understand a
format is fine. No code is taken. No third-party name appears anywhere in the
tree, in logs, in the UI, in messages or in code.

Vendored code is their code, not ours, so a vendored copy is out permanently.

## The two statements that disagreed

- `tests/no_third_party_code.rs` permitted a copy from another project under
  four conditions - Rust, MIT or Apache-2.0 or BSD, a vendor directory per
  upstream with the licence text beside the source, and a NOTICE entry naming
  the directory and the commit - and enforced every one of them.
- 44a2555, the commit that removed the vendored H.264 copy, stated the rule as a
  ban: "The rule is no third-party code, not merely no external dependency, so
  the copy goes."

Both were dated 2026-12-09, and neither outranked the other from inside the
tree. The owner's answer makes the second one the rule and the first one the
outlier: the four conditions read as permission for exactly what the rule
refuses, so they are gone and a vendor directory now fails the test by name.

## What the removal was actually justified by

Not by the ban. The H.264 copy was not compiled - no module named it. It was not
pristine: 37 of its 40 files differed from upstream a777d0f, about 2,700 lines,
with thiserror replaced by 22 hand-written impls. And its NOTICE entry deferred
the work with "a diff against a777d0f shows what we change later". Each of those
is a failure of the rule the test now enforces, which is why the removal would
have been right under either statement.

## Why a provenance line is not a confession

`crates/sigha-codecs/src/media/video/h264/cavlc_tables.rs` carries a header
saying where its 31 tables came from and what nobody has checked about them. It
is not an admission; it is the record that makes the claim checkable, and its
absence is what the rule exists to prevent: not a table we cannot license, a
table nobody can trace.
