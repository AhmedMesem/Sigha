# Guards that speak and do not refuse

**The rule.** A bound is worth what it refuses, not what it is named. When the
site that carries the number is not the site that refuses - or refuses one item
late - the number in the name is a description of an intention, and the real
ceiling is whatever the site that answers happens to allow.

The question to ask of every row, and of the next one found: **does the guard
that actually refuses carry the same number, and does it refuse at that number?**
If two numbers govern one path, which one wins is decided by the order the code
happens to run in. That is the fragile case, not the duplicated constant.

| limit | written at | refused by | permitted | closed? |
| --- | --- | --- | --- | --- |
| `MAX_STREAM` for ASCII85 | `crates/sigha-formats/src/pdf.rs`, at the top of `ascii_85`'s loop | `decode_stream`'s own check after every filter, the same sixty four megabytes | `MAX_STREAM + 4` for a stream that ended on the boundary | yes, `8dfbaa2`: the check moved in front of the write |
| items in one array | `crates/sigha-formats/src/pdf.rs`, after the push in `parse_object` | the same comparison, one item late | 1,000,001 items parsed, and the instrument reported the length past the limit | yes, `08906eb`: the check moved in front of the parse |
| `MAX_PIXELS` for a vp8l header | `src/webp/lossless.rs:37`, in `decode` | `:72`, the identical check at the top of `stream` | 80,000,000 pixels, and the file is refused either way | no: not a defect, a guard whose only job is the sentence |

## 1. ASCII85 - closed in `8dfbaa2`

The comparison ran at the top of each turn and the append after it, so the buffer
was allowed to stand exactly at the ceiling when a `z` arrived and leave the loop
four bytes past it. Measured on a stream of 16,777,217 `z` groups with no
terminator: `ascii_85` returned 67,108,868 bytes with no error, and the check
after the filters was what refused - so the sentence the user got was right and
the guard that wrote it was the second copy of the number.

It was the only arm in that match block shaped that way. `run_length`, the flate
arm and LZW all asked before they wrote. The fix moved the comparison in front of
the write for the `z` group, the five-character group and the short tail; the
check after the filters is untouched and is the second net now.

What it was not: a bomb. `z` turns one byte into four, so the buffer cannot
outrun its input by more than four times, and a payload continuing past the
boundary tripped the in-loop check on the next byte. The only stream that reached
the far side of the loop stopped dead on the boundary, which is what a truncated
file looks like.

Witnessed by the largest single allocation, not by the outcome:
67,108,864 with the check in front of the write, 134,217,728 with the three
in-loop checks removed. With the check after the filters removed the test stays
green, which is the proof that the arm refuses by itself.

## 2. Items in one array - closed in `08906eb`

`parse_object` parsed an element, pushed it, and compared afterwards, so the
array was built one item past its own number and that item was parsed in full - a
whole subtree, for a nested one. `sigha_guardmax::PDF_ARRAY_ITEMS` recorded the
length after the push, so the reported maximum was the one past the limit and
never the limit itself.

Nothing escaped the function, so this was never a leak; what it left unwritten is
how large an array the limit permits. Measured: `size_of::<Obj>()` is 48 bytes,
the vector's capacity at the limit is 1,048,576, so the largest single allocation
is 50,331,648 bytes for a two megabyte file. With the comparison removed the file
is read as a page: "an array of 1000001 items was read as 1 page(s)".

## 3. A vp8l header - the check that refuses is the one below it
site that carries the number is not the site that refuses, the number in the
name is a description of an intention, and the real ceiling is whatever the site
that answers happens to allow - including nothing at all.

The question to ask of every row here, and of the next one found: **does the
guard that actually refuses carry the same number?** If it does not, two numbers
govern one path, and which one wins is decided by the order the code happens to
run in. That is the fragile case, not the duplicated constant.

| limit | written at | refused by | permitted | closed? |
| --- | --- | --- | --- | --- |
| `MAX_STREAM` for ASCII85 | `crates/sigha-formats/src/pdf.rs:1489`, at the top of the loop | `:1274`, the same sixty four megabytes, after every filter | `MAX_STREAM + 4` for a stream that ended on the boundary | yes, `499bdae`: the check moved in front of the write |
| `MAX_PIXELS` for a vp8l header | `src/webp/lossless.rs:37`, in `decode` | `:72`, the identical check at the top of `stream` | 80,000,000 pixels, and the file is refused either way | no: not a defect, a guard whose only job is the sentence |

## 1. ASCII85 - closed in `499bdae`

```rust
// pdf.rs:1489, before
for &c in data {
    if out.len() > MAX_STREAM { return Err(..); }
    match c { b'z' => out.extend_from_slice(&[0, 0, 0, 0]), .. }
}
```

The comparison ran at the top of each turn and the append after it, so the
buffer was allowed to stand exactly at the ceiling when a `z` arrived and leave
the loop four bytes past it. Measured on a stream of 16,777,217 `z` groups with
no terminator: `ascii_85` returned 67,108,868 bytes with no error, and
`decode_stream`'s check at `:1274` was what refused - so the sentence the user
got was the right one and the guard that wrote it was the second copy of the
number, not the ASCII85 arm.

It was the only arm in that match block shaped that way. `run_length`, twenty
lines above at `:1437`, asked before it wrote, and so did the flate arm and LZW.
The fix moved the comparison in front of the write for the `z` group, the
five-character group and the short tail; `:1274` is untouched and is the second
net now.

What it was not: a bomb. `z` turns one byte into four, so the buffer cannot
outrun its input by more than four times, and a payload that continues past the
boundary tripped the in-loop check on the very next byte. The only stream that
reached the far side of the loop was one that stopped dead on the boundary,
which is what a truncated file looks like. The defect was a limit that was
written and did not limit.

How it is witnessed now (`tests/pdf_ascii85_stream_budget.rs`): the largest
single allocation during the call, not the outcome. With the check in front of
the write the buffer stops at 67,108,864 bytes, exactly the ceiling; with the
three in-loop checks removed the same call allocates 134,217,728 in one request
and the test reds on that number. With `:1274` removed instead the test stays
green, which is the proof that the arm refuses by itself and that `:1274` is no
longer the one that decides.

## 2. A vp8l header - the check that refuses is the one below it

`src/webp/lossless.rs:37` and `:72` are the same comparison on the same two
numbers, because `decode` parses the header and hands `stream` its own width and
height. Taking `:37` out changes the sentence and nothing else; the file is
refused by `:72` either way. So `:37` is a guard that speaks: it exists so the
top-level case can say "the header claims" instead of "a sub-image". Both sites
carry the same number today, which is the only reason this row is not a defect.

## A related rule: a ceiling that comes from the file is not a ceiling

A cap computed from document bytes asks the document how much memory it may have.
`src/meta.rs` inflated a png's colour profile under a gigabyte handed to every
caller, and a squashfs image's block size was the inflate's cap with only "not
zero and a power of two" in front of it. A cap that comes from the file is worse
than one that is merely too large: a too-large constant is wrong in one place and
can be measured, while a cap read from the document is different for every file.
refused by `:72` either way. Taking both out decodes it: 320,077,824 bytes of
rgba for a 28-byte file.

So `:37` is a guard that speaks: it exists so the top-level case can say "the
header claims" instead of "a sub-image". Both sites carry the same number today,
which is the only reason this row is second and not first - the day one of them
moves, a well-formed file is refused by a check nobody edited.

## What is not a row here

`run_length` (`:1437`), `LZWDecode` (`:1253`) and the flate arm (`:1236`) all
carry the same ceiling and all refuse inside themselves, before the buffer
exists. They were what the ASCII85 arm was compared against, and they are why
moving its check was a one-line change and not a redesign.
