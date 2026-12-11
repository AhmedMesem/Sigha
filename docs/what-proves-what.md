# What proves what

A green check is not a proof. The lists under `gates/laws/` are walks over the
source: they find a shape in the text and record that it is there. A row means
"no test has shown this is broken", not "this is proven", and every list says
so in its own header.

The properties that are proven, and where:

- `render_rgb_bytes` and `padded_picture_bytes` are proven in the kernel and
  linked from `tests/proofs.rs`.
- The containment law needs a rule the kernel does not have. It is a source
  check like the rest until that rule exists.

Everything else in these lists is a source check. Reading a green
`cargo xtask laws --check` as "the bounds are proven" is the misreading this file
exists to stop.
