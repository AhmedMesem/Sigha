#!/bin/bash
# the merge mutation witness, kept as evidence the suite bites.
# turns `merge` into "return only the first theorem's hypotheses" and expects
# tests/hypotheses.rs to fail. restore afterwards.
set -e
source "$HOME/.cargo/env"
cd /tmp/sigha/crates/burhan
cp src/kernel.rs /tmp/kernel.orig.$$
python3 - <<'PY'
p='src/kernel.rs'
s=open(p).read()
old='''    let mut v = a.to_vec();
    for p in b { if !v.contains(p) { v.push(p.clone()); } }
    v'''
assert s.count(old)==1
open(p,'w').write(s.replace(old,'    a.to_vec()'))
PY
if cargo test -q --test suite -- hypotheses > /tmp/mutmerge.log 2>&1; then
  echo "MUTATION NOT CAUGHT: hypotheses.rs passed with merge broken"; rc=1
else
  echo "MUTATION CAUGHT: $(grep -c 'must carry' /tmp/mutmerge.log) assertion(s) named the defect"; rc=0
fi
cp /tmp/kernel.orig.$$ src/kernel.rs
rm -f /tmp/kernel.orig.$$
exit $rc
