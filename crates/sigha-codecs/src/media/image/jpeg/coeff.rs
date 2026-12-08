//! JPEG files as a decoder sees them before the inverse transform, written from
//! ITU-T T.81.
//!
//! This module holds no pixels. It holds the quantised coefficients, the tables
//! they were coded with, the scan layout, and the bytes around the segments that
//! a decoder normally throws away. That is the whole list a byte-exact rebuild
//! needs, and it is not our invention: it is the same list the format's own JPEG
//! reconstruction data carries, because it is what a rebuild cannot do without.
//! A field missing here cannot be recovered later, and a field invented here is
//! one the rebuild cannot check.
//!
//! `write` is byte-exact by contract. Any file `parse` accepted must come back
//! identical, so the only definition of correct in this module is that the bytes
//! match, not that the picture looks right.

use crate::media::util::{err, MediaError, Result};

/// The order a DQT writes its 64 values in, as T.81 Figure A.6 numbers them.
/// The struct keeps values in natural order; the file keeps them in this one,
/// and a rebuild that writes them in the wrong order produces a file that
/// decodes to a different picture with no error anywhere.
const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Refusal names. A caller tells answers apart by these, never by matching the
/// English after them, and the probe prints the name alone.
pub mod refusal {
    /// Arithmetic coding (SOF9 to SOF11, SOF13 to SOF15): a different entropy
    /// coder, not a variation of this one.
    pub const ARITHMETIC: &str = "jpeg_coeff_arithmetic";
    /// Lossless JPEG (SOF3): no DCT, so no coefficients of the kind this module
    /// holds.
    pub const LOSSLESS: &str = "jpeg_coeff_lossless";
    /// Hierarchical progression (DHP and EXP): a frame built from other frames.
    pub const HIERARCHICAL: &str = "jpeg_coeff_hierarchical";
    /// A sample precision other than 8 bits.
    pub const PRECISION: &str = "jpeg_coeff_precision";
    /// A DNL segment: the height is only known at the end of the scan.
    pub const DNL: &str = "jpeg_coeff_dnl";
    /// Four-component CMYK: refused until it is proved, not because it is hard.
    pub const CMYK: &str = "jpeg_coeff_cmyk";
}

/// A refusal with its name in front, so the name survives the string error type
/// this crate uses and a caller can match on it without reading prose.
pub fn refuse(name: &str, what: &str) -> MediaError {
    MediaError(format!("{name}: {what}"))
}

/// The frame type, named by the marker that announced it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// SOF0: Huffman coded, sequential, 8-bit samples.
    Baseline,
    /// SOF1: Huffman coded, extended sequential, 8-bit samples.
    Extended,
    /// SOF2: Huffman coded, progressive.
    Progressive,
}

impl Frame {
    /// The marker byte this frame type is written with.
    pub fn marker(self) -> u8 {
        match self {
            Frame::Baseline => 0xC0,
            Frame::Extended => 0xC1,
            Frame::Progressive => 0xC2,
        }
    }
}

/// One quantisation table, as the file carries it.
#[derive(Clone, Debug)]
pub struct QuantTable {
    /// The 64 values in natural (row-major) order, not zigzag.
    pub values: [u16; 64],
    /// 0 for 8-bit values, 1 for 16-bit.
    pub precision: u8,
    /// The table index the DQT named, 0 to 3.
    pub index: u8,
    /// True when no further table follows this one inside the same DQT segment.
    pub is_last: bool,
}

/// Which class of coefficient a Huffman table codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Dc,
    Ac,
}

/// One Huffman table, as the file carries it: 16 code-length counts and the
/// symbols in code order. The codes themselves are derived, never stored,
/// because a stored code is a second answer to the same question.
#[derive(Clone, Debug)]
pub struct HuffTable {
    pub class: Class,
    /// The table slot the DHT named, 0 to 3.
    pub slot: u8,
    pub counts: [u8; 16],
    pub symbols: Vec<u8>,
    /// True when no further table follows this one inside the same DHT segment.
    pub is_last: bool,
}

/// One frame component: sampling factors, the quant table it uses, and how many
/// blocks its plane holds.
#[derive(Clone, Debug)]
pub struct Component {
    pub id: u8,
    pub h: u8,
    pub v: u8,
    pub quant: u8,
    pub blocks_x: u16,
    pub blocks_y: u16,
}

/// One component inside one scan, with the tables that scan selected for it.
#[derive(Clone, Debug)]
pub struct ScanComponent {
    pub id: u8,
    pub dc: u8,
    pub ac: u8,
}

/// One scan header and the two things a rebuild needs that a decoder does not:
/// where the encoder flushed the bit buffer, and the zero runs it wrote before
/// an end-of-block that a decoder would have accepted without them.
#[derive(Clone, Debug)]
pub struct Scan {
    /// Start of spectral selection, in zigzag order.
    pub ss: u8,
    /// End of spectral selection, in zigzag order.
    pub se: u8,
    /// Successive approximation, high.
    pub ah: u8,
    /// Successive approximation, low.
    pub al: u8,
    pub components: Vec<ScanComponent>,
    /// Block indices, in this scan's coding order, where the encoder ended the
    /// bit buffer and wrote a restart marker.
    pub reset_points: Vec<u32>,
    /// Blocks that carried extra zero runs before their end-of-block symbol.
    pub extra_zero_runs: Vec<ExtraZeroRun>,
    /// The bits the encoder left in the last byte of the scan, when they are not
    /// the all-ones a decoder assumes. Right-aligned; the count is whatever the
    /// writer's bit position implies.
    pub pad_bits: Option<u8>,
}

/// Extra zero runs before one block's end-of-block symbol.
#[derive(Clone, Debug)]
pub struct ExtraZeroRun {
    pub block: u32,
    pub runs: u16,
}

/// One component's coefficients: 64 per block, natural order, DC first.
#[derive(Clone, Debug)]
pub struct Plane {
    pub blocks_x: u16,
    pub blocks_y: u16,
    /// `blocks_x * blocks_y * 64` values. Quantised, never dequantised.
    pub values: Vec<i16>,
}

/// A whole JPEG file, in the form a byte-exact rebuild needs.
#[derive(Clone, Debug)]
pub struct Jpeg {
    pub frame: Frame,
    pub width: u16,
    pub height: u16,
    /// The restart interval from DRI, 0 when the file has none.
    pub restart_interval: u16,
    pub quant: Vec<QuantTable>,
    pub huffman: Vec<HuffTable>,
    pub components: Vec<Component>,
    pub scans: Vec<Scan>,
    /// Every marker byte in file order, APPn and COM included. This is the
    /// authority `write` follows: a segment is written because the order names
    /// it, not because a struct happens to be non-empty.
    pub marker_order: Vec<u8>,
    /// APPn payloads, in the order their markers appear.
    pub app: Vec<Vec<u8>>,
    /// COM payloads, in the order their markers appear.
    pub com: Vec<Vec<u8>>,
    /// Bytes between segments, one entry per marker in `marker_order`: fill
    /// bytes, stray data, anything a decoder skipped. Empty when there is none.
    pub inter_marker: Vec<Vec<u8>>,
    /// Bytes after EOI, stored verbatim.
    pub tail: Vec<u8>,
    /// One plane per component, in component order.
    pub coeffs: Vec<Plane>,
}


/// Write `j` into `out`, byte for byte.
///
/// The order of segments comes from `marker_order`, the tables and coefficients
/// from the structures above, and nothing is inferred from the picture.
pub fn write(j: &Jpeg, out: &mut Vec<u8>) -> Result<()> {
    if j.marker_order.first() != Some(&0xD8) {
        return err("jpeg: marker order does not start with SOI");
    }
    if j.marker_order.last() != Some(&0xD9) {
        return err("jpeg: marker order does not end with EOI");
    }

    let mut app = 0usize;
    let mut com = 0usize;
    let mut qt = 0usize;
    let mut ht = 0usize;
    let mut scan = 0usize;

    for (i, &m) in j.marker_order.iter().enumerate() {
        if let Some(between) = j.inter_marker.get(i) {
            out.extend_from_slice(between);
        }
        match m {
            0xD8 | 0xD9 => out.extend_from_slice(&[0xFF, m]),
            0xDB => {
                let mut body = Vec::new();
                loop {
                    let t = j.quant.get(qt).ok_or_else(|| {
                        MediaError("jpeg: marker order names more quantisation tables than the file carries".into())
                    })?;
                    qt += 1;
                    body.push(if t.precision == 0 { t.index } else { 0x10 | t.index });
                    for &i in ZIGZAG.iter() {
                        let v = t.values[i];
                        if t.precision == 0 {
                            body.push(v as u8);
                        } else {
                            body.extend_from_slice(&v.to_be_bytes());
                        }
                    }
                    if t.is_last {
                        break;
                    }
                }
                segment(out, 0xDB, &body);
            }
            0xC4 => {
                let mut body = Vec::new();
                loop {
                    let t = j.huffman.get(ht).ok_or_else(|| {
                        MediaError("jpeg: marker order names more Huffman tables than the file carries".into())
                    })?;
                    ht += 1;
                    body.push(match t.class {
                        Class::Dc => t.slot,
                        Class::Ac => 0x10 | t.slot,
                    });
                    body.extend_from_slice(&t.counts);
                    body.extend_from_slice(&t.symbols);
                    if t.is_last {
                        break;
                    }
                }
                segment(out, 0xC4, &body);
            }
            0xC0 | 0xC1 | 0xC2 => {
                if m != j.frame.marker() {
                    return err("jpeg: frame marker does not match the frame type");
                }
                let mut body = Vec::with_capacity(6 + 3 * j.components.len());
                body.push(8);
                body.extend_from_slice(&j.height.to_be_bytes());
                body.extend_from_slice(&j.width.to_be_bytes());
                body.push(j.components.len() as u8);
                for c in &j.components {
                    body.push(c.id);
                    body.push((c.h << 4) | c.v);
                    body.push(c.quant);
                }
                segment(out, m, &body);
            }
            0xDD => segment(out, 0xDD, &j.restart_interval.to_be_bytes()),
            0xDA => {
                let s = j.scans.get(scan).ok_or_else(|| {
                    MediaError("jpeg: marker order names more scans than the file carries".into())
                })?;
                scan += 1;
                let mut body = Vec::with_capacity(1 + 2 * s.components.len() + 3);
                body.push(s.components.len() as u8);
                for c in &s.components {
                    body.push(c.id);
                    body.push((c.dc << 4) | c.ac);
                }
                body.push(s.ss);
                body.push(s.se);
                body.push((s.ah << 4) | s.al);
                segment(out, 0xDA, &body);
                scan_data(j, s, ht, out)?;
            }
            0xE0..=0xEF => {
                let payload = j.app.get(app).ok_or_else(|| {
                    MediaError("jpeg: marker order names more APP segments than the file carries".into())
                })?;
                app += 1;
                segment(out, m, payload);
            }
            0xFE => {
                let payload = j.com.get(com).ok_or_else(|| {
                    MediaError("jpeg: marker order names more COM segments than the file carries".into())
                })?;
                com += 1;
                segment(out, 0xFE, payload);
            }
            other => return err(format!("jpeg: marker {other:02x} in the marker order is not one this writer knows")),
        }
    }
    out.extend_from_slice(&j.tail);
    Ok(())
}

/// A marker and its length-prefixed body. The length counts itself and not the
/// marker, which is the off-by-two every first implementation of this gets wrong.
fn segment(out: &mut Vec<u8>, marker: u8, body: &[u8]) {
    out.extend_from_slice(&[0xFF, marker]);
    out.extend_from_slice(&((body.len() + 2) as u16).to_be_bytes());
    out.extend_from_slice(body);
}

/// The entropy-coded bytes of one scan.
///
/// Five kinds of scan share this loop because they share the geometry and the
/// restart markers, and differ only in what one block costs: sequential, DC
/// first, DC refinement, AC first, AC refinement. The refinement scans carry
/// state across blocks, an end-of-block run counter and two sets of correction
/// bits (the run's, and the block being coded), and that state is flushed at
/// exactly the points the file recorded, never at points this writer invents.
fn scan_data(j: &Jpeg, s: &Scan, defined: usize, out: &mut Vec<u8>) -> Result<()> {
    let hmax = j.components.iter().map(|c| c.h).max().unwrap_or(1);
    let vmax = j.components.iter().map(|c| c.v).max().unwrap_or(1);
    let interleaved = s.components.len() > 1;

    // MCU geometry: an interleaved scan walks the frame in MCUs of hmax*vmax
    // blocks, a single-component scan walks its own block grid one block at a
    // time (T.81 A.2.3).
    let (mcus_x, mcus_y) = if interleaved {
        let mx = (j.width as usize + 8 * hmax as usize - 1) / (8 * hmax as usize);
        let my = (j.height as usize + 8 * vmax as usize - 1) / (8 * vmax as usize);
        (mx, my)
    } else {
        let c = component(j, s.components[0].id)?;
        (c.blocks_x as usize, c.blocks_y as usize)
    };

    let sequential = s.ss == 0 && s.se == 63;
    let dc_first = s.ss == 0 && s.se == 0 && s.ah == 0;
    let dc_refine = s.ss == 0 && s.se == 0 && s.ah > 0;
    let ac_first = s.ss > 0 && s.ah == 0;
    let ac_refine = s.ss > 0 && s.ah > 0;

    // A scan carries a table selector for both classes, but only uses the ones
    // its kind codes with: a DC scan names an AC table it never reads, and a
    // file is free to leave that table undefined.
    let needs_dc = sequential || dc_first || dc_refine;
    let needs_ac = sequential || ac_first || ac_refine;
    let mut tables: Vec<(u8, EncTable, EncTable)> = Vec::new();
    for sc in &s.components {
        let dc = if needs_dc { EncTable::new(huff(j, Class::Dc, sc.dc, defined)?) } else { EncTable::absent() };
        let ac = if needs_ac { EncTable::new(huff(j, Class::Ac, sc.ac, defined)?) } else { EncTable::absent() };
        tables.push((sc.id, dc, ac));
    }

    let mut bw = BitWriter { out, acc: 0, n: 0 };
    let mut pred = vec![0i32; j.components.len()];
    let mut eobrun: u32 = 0;
    let mut run_bits: Vec<u8> = Vec::new();
    let mut block_bits: Vec<u8> = Vec::new();
    let mut block_index: u32 = 0;
    let mut rst = 0usize;
    let mut next_rst_at = s.reset_points.first().copied();
    let mut last_ac = &tables[0].2;

    for my in 0..mcus_y {
        for mx in 0..mcus_x {
            for (ci, sc) in s.components.iter().enumerate() {
                let comp_pos = j.components.iter().position(|c| c.id == sc.id)
                    .ok_or_else(|| MediaError("jpeg: scan names a component the frame does not have".into()))?;
                let comp = &j.components[comp_pos];
                let (nx, ny) = if interleaved { (comp.h as usize, comp.v as usize) } else { (1, 1) };
                let (_, dc, ac) = &tables[ci];
                last_ac = ac;
                for by in 0..ny {
                    for bx in 0..nx {
                        if let Some(at) = next_rst_at {
                            if block_index == at {
                                if ac_first || ac_refine {
                                    flush_eobrun(&mut bw, &mut eobrun, &mut run_bits, ac);
                                }
                                bw.flush(0xFF);
                                bw.out.push(0xFF);
                                bw.out.push(0xD0 + (rst % 8) as u8);
                                rst += 1;
                                for p in pred.iter_mut() {
                                    *p = 0;
                                }
                                next_rst_at = s.reset_points.get(rst).copied();
                            }
                        }
                        let gx = if interleaved { mx * nx + bx } else { mx };
                        let gy = if interleaved { my * ny + by } else { my };
                        let plane = &j.coeffs[comp_pos];
                        let at = (gy * plane.blocks_x as usize + gx) * 64;
                        let block = plane.values.get(at..at + 64).ok_or_else(|| {
                            MediaError("jpeg: the coefficient plane is smaller than the frame it describes".into())
                        })?;
                        if sequential {
                            let extra = s
                                .extra_zero_runs
                                .iter()
                                .find(|e| e.block == block_index)
                                .map(|e| e.runs)
                                .unwrap_or(0);
                            block_codes(&mut bw, dc, ac, block, &mut pred[comp_pos], extra);
                        } else if dc_first {
                            // A DC coefficient takes the point transform by
                            // arithmetic shift, which floors a negative value;
                            // AC coefficients round toward zero instead. Both
                            // rules are in T.81 G.1.2, and using one for the
                            // other produces a file that decodes to a different
                            // picture with no error anywhere.
                            let shifted = (block[0] as i32) >> s.al;
                            let diff = shifted - pred[comp_pos];
                            pred[comp_pos] = shifted;
                            emit_dc(&mut bw, dc, diff);
                        } else if dc_refine {
                            bw.put((((block[0] as i32) >> s.al) & 1) as u32, 1);
                        } else if ac_first {
                            ac_first_block(&mut bw, ac, block, s, &mut eobrun, &mut run_bits, &mut block_bits);
                        } else {
                            ac_refine_block(&mut bw, ac, block, s, &mut eobrun, &mut run_bits, &mut block_bits);
                        }
                        block_index += 1;
                    }
                }
            }
        }
    }
    if ac_first || ac_refine {
        flush_eobrun(&mut bw, &mut eobrun, &mut run_bits, last_ac);
    }
    bw.flush(s.pad_bits.unwrap_or(0xFF));
    Ok(())
}

/// One DC symbol and its bits.
fn emit_dc(bw: &mut BitWriter, dc: &EncTable, diff: i32) {
    let (size, bits) = amplitude(diff);
    bw.put(dc.code(size), dc.len(size));
    if size > 0 {
        bw.put(bits, size);
    }
}

/// The point transform of an AC coefficient: divide by `2^al` rounding toward
/// zero. A DC coefficient takes the same transform by arithmetic shift, which
/// floors instead, and the two rules are not interchangeable.
fn shift_toward_zero(v: i32, al: u8) -> i32 {
    if v < 0 {
        -((-v) >> al)
    } else {
        v >> al
    }
}

/// How many bits it takes to write a value, zero included.
fn nbits(v: u32) -> u8 {
    (32 - v.leading_zeros()) as u8
}

/// End an end-of-block run: the run's symbol, the run's own bits, and then the
/// correction bits that the run was holding. Correction bits that belong to the
/// block being coded are not this function's business; they go out after the
/// next symbol, which is where the file put them.
fn flush_eobrun(bw: &mut BitWriter, eobrun: &mut u32, run_bits: &mut Vec<u8>, ac: &EncTable) {
    if *eobrun > 0 {
        // The symbol names a band of run lengths, and the bits below it carry
        // the run's offset inside that band: a run of one block is symbol 0x00
        // with no bits at all.
        let n = nbits(*eobrun) - 1;
        let sym = n << 4;
        bw.put(ac.code(sym), ac.len(sym));
        if n > 0 {
            bw.put(*eobrun - (1u32 << n), n);
        }
        *eobrun = 0;
    }
    for b in run_bits.drain(..) {
        bw.put(b as u32, 1);
    }
}

/// Close a block that ended in zeros or in correction bits: it becomes part of
/// an end-of-block run, and its correction bits join the run's.
fn end_run(bw: &mut BitWriter, ac: &EncTable, eobrun: &mut u32, run_bits: &mut Vec<u8>, block_bits: &mut Vec<u8>) {
    *eobrun += 1;
    run_bits.append(block_bits);
    // The run counter and the correction-bit buffer both have a ceiling, and
    // past either one the run has to be written out early.
    if *eobrun == 0x7FFF || run_bits.len() > 937 {
        flush_eobrun(bw, eobrun, run_bits, ac);
    }
}

/// One block of a first AC scan: the run-length symbols for coefficients that
/// become nonzero in this pass, and an end-of-block run for the tail.
fn ac_first_block(
    bw: &mut BitWriter,
    ac: &EncTable,
    block: &[i16],
    s: &Scan,
    eobrun: &mut u32,
    run_bits: &mut Vec<u8>,
    block_bits: &mut Vec<u8>,
) {
    let mut r = 0u8;
    for k in s.ss as usize..=s.se as usize {
        let v = block[ZIGZAG[k]] as i32;
        // A coefficient smaller than this pass's quantum is a zero here: it
        // becomes nonzero in a later refinement pass, not in this one.
        let t = shift_toward_zero(v, s.al);
        if t == 0 {
            r += 1;
            continue;
        }
        // A block with a coefficient in the band cannot join the run that was
        // open: the run has to go out before this block's first symbol.
        if *eobrun > 0 {
            flush_eobrun(bw, eobrun, run_bits, ac);
        }
        while r > 15 {
            bw.put(ac.code(0xF0), ac.len(0xF0));
            r -= 16;
        }
        let (size, bits) = amplitude(t);
        let sym = (r << 4) | size;
        bw.put(ac.code(sym), ac.len(sym));
        bw.put(bits, size);
        r = 0;
    }
    if r > 0 {
        end_run(bw, ac, eobrun, run_bits, block_bits);
    }
}

/// One block of an AC refinement scan: one bit for every coefficient that was
/// already nonzero, a symbol for the ones that become nonzero in this pass, and
/// the correction bits buffered until the next symbol can carry them.
fn ac_refine_block(
    bw: &mut BitWriter,
    ac: &EncTable,
    block: &[i16],
    s: &Scan,
    eobrun: &mut u32,
    run_bits: &mut Vec<u8>,
    block_bits: &mut Vec<u8>,
) {
    let ss = s.ss as usize;
    let se = s.se as usize;
    let al = s.al;

    // Pre-pass: the absolute values after the point transform, and the last
    // coefficient that becomes nonzero in this pass. Everything after that one
    // is either a correction bit or a zero, and neither ends the block early.
    let mut abs = [0i32; 64];
    let mut eob = ss;
    for k in ss..=se {
        let v = block[ZIGZAG[k]] as i32;
        let a = v.abs() >> al;
        abs[k] = a;
        if a == 1 {
            eob = k;
        }
    }

    let mut r = 0u8;
    for k in ss..=se {
        let a = abs[k];
        if a == 0 {
            r += 1;
            continue;
        }
        while r > 15 && k <= eob {
            flush_eobrun(bw, eobrun, run_bits, ac);
            bw.put(ac.code(0xF0), ac.len(0xF0));
            for b in block_bits.drain(..) {
                bw.put(b as u32, 1);
            }
            r -= 16;
        }
        if a > 1 {
            // Already nonzero: only its next bit goes out, buffered until the
            // next symbol can carry it.
            block_bits.push((a & 1) as u8);
            continue;
        }
        flush_eobrun(bw, eobrun, run_bits, ac);
        let sym = (r << 4) | 1;
        bw.put(ac.code(sym), ac.len(sym));
        bw.put(if block[ZIGZAG[k]] > 0 { 1 } else { 0 }, 1);
        for b in block_bits.drain(..) {
            bw.put(b as u32, 1);
        }
        r = 0;
    }
    if r > 0 || !block_bits.is_empty() {
        end_run(bw, ac, eobrun, run_bits, block_bits);
    }
}

fn component(j: &Jpeg, id: u8) -> Result<&Component> {
    j.components
        .iter()
        .find(|c| c.id == id)
        .ok_or_else(|| MediaError("jpeg: scan names a component the frame does not have".into()))
}

/// The table a scan uses: the last definition of that slot that the marker
/// order has already written, because a file may redefine a table between scans
/// and an entropy decoder reads the definition in effect when the scan starts.
fn huff(j: &Jpeg, class: Class, slot: u8, defined: usize) -> Result<&HuffTable> {
    j.huffman[..defined.min(j.huffman.len())]
        .iter()
        .rev()
        .find(|t| t.class == class && t.slot == slot)
        .ok_or_else(|| MediaError(format!("jpeg: scan names a Huffman table the file does not carry ({class:?} {slot})")))
}

/// One block: the DC difference, then the AC run-length symbols, then whatever
/// the encoder wrote before the end-of-block.
fn block_codes(bw: &mut BitWriter, dc: &EncTable, ac: &EncTable, block: &[i16], pred: &mut i32, extra_runs: u16) {
    let diff = block[0] as i32 - *pred;
    *pred = block[0] as i32;
    let (size, bits) = amplitude(diff);
    bw.put(dc.code(size), dc.len(size));
    if size > 0 {
        bw.put(bits, size);
    }
    let mut run = 0u16;
    for k in 1..64 {
        // The scan walks zigzag positions; the plane keeps natural order.
        let v = block[ZIGZAG[k]] as i32;
        if v == 0 {
            run += 1;
            continue;
        }
        while run >= 16 {
            bw.put(ac.code(0xF0), ac.len(0xF0));
            run -= 16;
        }
        let (size, bits) = amplitude(v);
        let sym = ((run as u8) << 4) | size;
        bw.put(ac.code(sym), ac.len(sym));
        bw.put(bits, size);
        run = 0;
    }
    if run > 0 {
        for _ in 0..extra_runs {
            bw.put(ac.code(0xF0), ac.len(0xF0));
        }
        bw.put(ac.code(0x00), ac.len(0x00));
    } else {
        for _ in 0..extra_runs {
            bw.put(ac.code(0xF0), ac.len(0xF0));
        }
    }
}

/// The JPEG amplitude category of a value, and the bits that follow the symbol.
fn amplitude(v: i32) -> (u8, u32) {
    if v == 0 {
        return (0, 0);
    }
    let mag = v.unsigned_abs();
    let size = 32 - mag.leading_zeros();
    let bits = if v > 0 { v as u32 } else { (v - 1) as u32 & ((1u32 << size) - 1) };
    (size as u8, bits)
}

/// Canonical Huffman codes for one table, derived from the counts and symbols
/// exactly as T.81 Annex C does.
struct EncTable {
    codes: [u32; 256],
    lens: [u8; 256],
}

impl EncTable {
    /// The stand-in for a class of table this scan does not code with.
    fn absent() -> EncTable {
        EncTable { codes: [0u32; 256], lens: [0u8; 256] }
    }

    fn new(t: &HuffTable) -> EncTable {
        let mut codes = [0u32; 256];
        let mut lens = [0u8; 256];
        let mut code = 0u32;
        let mut k = 0usize;
        for (i, &count) in t.counts.iter().enumerate() {
            let len = i as u8 + 1;
            for _ in 0..count {
                if let Some(&sym) = t.symbols.get(k) {
                    codes[sym as usize] = code;
                    lens[sym as usize] = len;
                }
                code += 1;
                k += 1;
            }
            code <<= 1;
        }
        EncTable { codes, lens }
    }

    fn code(&self, sym: u8) -> u32 {
        self.codes[sym as usize]
    }

    fn len(&self, sym: u8) -> u8 {
        self.lens[sym as usize]
    }
}

/// Bits, most significant first, with the byte stuffing the format requires.
struct BitWriter<'a> {
    out: &'a mut Vec<u8>,
    acc: u32,
    n: u32,
}

impl BitWriter<'_> {
    fn put(&mut self, bits: u32, len: u8) {
        if len == 0 {
            return;
        }
        self.acc = (self.acc << len) | (bits & ((1u32 << len) - 1));
        self.n += len as u32;
        while self.n >= 8 {
            let b = (self.acc >> (self.n - 8)) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0x00);
            }
            self.n -= 8;
        }
    }

    /// Fill the last byte and leave the writer byte-aligned. `pad` is used for
    /// the bits that remain, all ones unless the encoder wrote something else.
    fn flush(&mut self, pad: u8) {
        if self.n > 0 {
            let free = 8 - self.n;
            let bits = (pad as u32) >> (8 - free as u32) & ((1u32 << free) - 1);
            let b = ((self.acc << free) | bits) as u8;
            self.out.push(b);
            if b == 0xFF {
                self.out.push(0x00);
            }
            self.acc = 0;
            self.n = 0;
        }
    }
}
