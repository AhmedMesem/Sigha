//! CELT's coarse energy model: the probability table the format defines.
//!
//! This module is a table, not a decoder. It holds the constants RFC 6716 section
//! 4.3.2.1 defines for the coarse energy of a CELT frame - a Laplace probability
//! model per band, indexed by frame size and by whether the frame is coded intra or
//! with the previous frame's energy, plus the mean energy of each band in Q4.
//!
//! Provenance: these are format constants transcribed from the standard's own
//! definition of the format (RFC 6716, section 4.3.2.1, and the model the RFC
//! defines normatively for it), in the same way the tree carries the H.264
//! coefficient tables and the JBIG2 Huffman tables: numbers a standard defines, in
//! our own array, with the section named. No implementation's code, identifiers or
//! file names appear here.
//!
//! The table is not trusted because it is transcribed. It is trusted when a decoded
//! frame matches the checked-in expected PCM, because a wrong probability and a
//! wrong band layout both produce sound and only the samples can tell them apart.

/// The coarse energy model, indexed by frame size (120, 240, 480 and 960 samples),
/// then by prediction (0 = inter, using the previous frame's energy; 1 = intra),
/// then by band. Two numbers per band: band `b` uses entries `2*b` and `2*b + 1`.
pub const COARSE_ENERGY_MODEL: [[[u8; 42]; 2]; 4] = [
    // 120-sample frames
    [

        // inter
        [

            72, 127, 65, 129, 66, 128, 65, 128, 64, 128, 62, 128, 64, 128,
            64, 128, 92, 78, 92, 79, 92, 78, 90, 79, 116, 41, 115, 40,
            114, 40, 132, 26, 132, 26, 145, 17, 161, 12, 176, 10, 177, 11,
        ],
        // intra
        [

            24, 179, 48, 138, 54, 135, 54, 132, 53, 134, 56, 133, 55, 132,
            55, 132, 61, 114, 70, 96, 74, 88, 75, 88, 87, 74, 89, 66,
            91, 67, 100, 59, 108, 50, 120, 40, 122, 37, 97, 43, 78, 50,
        ],
    ],
    // 240-sample frames
    [

        // inter
        [

            83, 78, 84, 81, 88, 75, 86, 74, 87, 71, 90, 73, 93, 74,
            93, 74, 109, 40, 114, 36, 117, 34, 117, 34, 143, 17, 145, 18,
            146, 19, 162, 12, 165, 10, 178, 7, 189, 6, 190, 8, 177, 9,
        ],
        // intra
        [

            23, 178, 54, 115, 63, 102, 66, 98, 69, 99, 74, 89, 71, 91,
            73, 91, 78, 89, 86, 80, 92, 66, 93, 64, 102, 59, 103, 60,
            104, 60, 117, 52, 123, 44, 138, 35, 133, 31, 97, 38, 77, 45,
        ],
    ],
    // 480-sample frames
    [

        // inter
        [

            61, 90, 93, 60, 105, 42, 107, 41, 110, 45, 116, 38, 113, 38,
            112, 38, 124, 26, 132, 27, 136, 19, 140, 20, 155, 14, 159, 16,
            158, 18, 170, 13, 177, 10, 187, 8, 192, 6, 175, 9, 159, 10,
        ],
        // intra
        [

            21, 178, 59, 110, 71, 86, 75, 85, 84, 83, 91, 66, 88, 73,
            87, 72, 92, 75, 98, 72, 105, 58, 107, 54, 115, 52, 114, 55,
            112, 56, 129, 51, 132, 40, 150, 33, 140, 29, 98, 35, 77, 42,
        ],
    ],
    // 960-sample frames
    [

        // inter
        [

            42, 121, 96, 66, 108, 43, 111, 40, 117, 44, 123, 32, 120, 36,
            119, 33, 127, 33, 134, 34, 139, 21, 147, 23, 152, 20, 158, 25,
            154, 26, 166, 21, 173, 16, 184, 13, 184, 10, 150, 13, 139, 15,
        ],
        // intra
        [

            22, 178, 63, 114, 74, 82, 84, 83, 92, 82, 103, 62, 96, 72,
            96, 67, 101, 73, 107, 72, 113, 55, 118, 52, 125, 52, 118, 52,
            117, 55, 135, 49, 137, 39, 157, 32, 145, 29, 97, 33, 77, 40,
        ],
    ],
];

/// The mean energy of each band in Q4, which the decoder subtracts before the
/// prediction and adds back after it.
pub const BAND_MEAN_Q4: [i8; 25] = [
    103, 100, 92, 85, 81, 77, 72, 70, 78, 75, 73, 71, 78, 74, 69, 72, 70, 74, 76, 71, 60, 60, 60, 60, 60,
];

/// The time-domain prediction coefficient per frame size, in Q15: how much of the
/// previous frame's energy for the same band carries into this one. Zero for an
/// intra frame, which predicts from nothing in time.
pub const PRED_COEF_Q15: [u32; 4] = [29440, 26112, 21248, 16384];

/// The frequency-domain prediction coefficient per frame size, in Q15: how much
/// of the band below carries into this one.
pub const BETA_COEF_Q15: [u32; 4] = [30147, 22282, 12124, 6554];

/// The frequency-domain coefficient an intra frame uses, in Q15. RFC 6716 section
/// 4.3.2.1 states this one in the text, as 4915/32768.
pub const BETA_INTRA_Q15: u32 = 4915;

/// The coarse energy of one band is an integer number of 6 dB steps, carried at
/// ten fractional bits, which is the resolution the format states for the coarse
/// quantisation (RFC 6716 section 4.3.2.1).
pub const ENERGY_FRACTION_BITS: u32 = 10;

/// The lowest a band's energy may be before prediction, in the same units. The
/// format clamps here so that a fixed-point decoder and a floating-point one stay
/// in the same state across a long run of frames.
pub const ENERGY_FLOOR: i32 = -9;

/// The highest a band's predicted energy may reach, in the same units, for the
/// same reason.
pub const ENERGY_CEILING: i32 = 28;

/// Where the coarse energy symbols come from.
///
/// The symbols are not decoded here: they come out of the range decoder, and how
/// many bits are left decides which of the format's three fallbacks applies. This
/// trait keeps the arithmetic in this module testable without a bitstream, and
/// keeps the one piece that is still missing - the Laplace symbol decode - as a
/// single unnamed hole rather than a wrong guess buried in a loop.
pub trait EnergySymbols {
    /// Bits the frame still has, as the range decoder counts them.
    fn bits_left(&self) -> u32;
    /// One Laplace-distributed value with the band's two parameters.
    fn laplace(&mut self, fs: u32, decay: u32) -> i32;
    /// The small-energy fallback's symbol, already mapped to a signed value.
    fn small_energy(&mut self) -> i32;
    /// The one-bit fallback: true reads as zero, false as minus one.
    fn one_bit(&mut self) -> bool;
}

/// Decode the coarse energy of every band of one frame, in place.
///
/// `energy` holds one row of `bands` values per channel, carried across frames:
/// on entry it is the previous frame's energy, on exit this frame's. `bands` is
/// how many bands the frame codes; the model repeats its last entry for band 20
/// and above, which is why the table is indexed by the band capped at 20.
pub fn decode_coarse_energy(
    symbols: &mut dyn EnergySymbols,
    frame_size_index: usize,
    intra: bool,
    channels: usize,
    bands: usize,
    energy: &mut [i32],
) {
    let model = &COARSE_ENERGY_MODEL[frame_size_index][usize::from(intra)];
    let coef = if intra { 0 } else { PRED_COEF_Q15[frame_size_index] };
    let beta = if intra { BETA_INTRA_Q15 } else { BETA_COEF_Q15[frame_size_index] };
    let mut previous = [0i32; 2];

    for band in 0..bands {
        for channel in 0..channels.min(2) {
            let index = band + channel * bands;
            let remaining = symbols.bits_left();
            let qi = if remaining >= 15 {
                let pi = 2 * band.min(20);
                symbols.laplace(u32::from(model[pi]) << 7, u32::from(model[pi + 1]) << 6)
            } else if remaining >= 2 {
                symbols.small_energy()
            } else if remaining >= 1 {
                if symbols.one_bit() { 0 } else { -1 }
            } else {
                -1
            };
            let q = qi << ENERGY_FRACTION_BITS;

            let carried = energy[index].max(ENERGY_FLOOR << ENERGY_FRACTION_BITS);
            let predicted = mul_q15(coef, carried) + previous[channel] + q;
            energy[index] = predicted.clamp(
                -(ENERGY_CEILING << ENERGY_FRACTION_BITS),
                ENERGY_CEILING << ENERGY_FRACTION_BITS,
            );
            previous[channel] += q - mul_q15(beta, q);
        }
    }
}

/// One Q15 multiply, truncating toward zero the way the format's fixed-point
/// arithmetic does.
fn mul_q15(coef: u32, value: i32) -> i32 {
    ((i64::from(coef) * i64::from(value)) >> 15) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FNV-1a, the same digest the oracle pins use, over the table's bytes in
    /// declaration order.
    fn fnv1a(bytes: impl IntoIterator<Item = u8>) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in bytes {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash
    }

    /// The table is a transcription, so the thing worth pinning is that it does not
    /// drift: a shifted or mistyped number changes the digest. This does not say the
    /// numbers are right - only a decoded frame matching the checked-in expected PCM
    /// can say that - it says nobody edited them by accident.
    #[test]
    fn coarse_energy_model_matches_the_transcribed_table() {
        let model: Vec<u8> = COARSE_ENERGY_MODEL
            .iter()
            .flat_map(|by_size| by_size.iter())
            .flat_map(|by_prediction| by_prediction.iter().copied())
            .collect();
        assert_eq!(model.len(), 336, "4 frame sizes x 2 predictions x 42 entries");
        assert_eq!(fnv1a(model), 0xab83_60d1_090a_e161);

        let means: Vec<u8> = BAND_MEAN_Q4.iter().map(|&mean| mean as u8).collect();
        assert_eq!(means.len(), 25, "one mean per band of the layout table plus padding");
        assert_eq!(fnv1a(means), 0x44bb_2b36_c745_91a6);
    }

    /// A scripted symbol source: it hands out the values it was given and counts
    /// nothing, so the arithmetic can be checked without a bitstream.
    struct Scripted {
        values: Vec<i32>,
        next: usize,
        bits: u32,
    }

    impl Scripted {
        fn new(values: Vec<i32>) -> Scripted {
            Scripted { values, next: 0, bits: 1_000 }
        }
    }

    impl EnergySymbols for Scripted {
        fn bits_left(&self) -> u32 {
            self.bits
        }
        fn laplace(&mut self, _fs: u32, _decay: u32) -> i32 {
            let v = self.values.get(self.next).copied().unwrap_or(0);
            self.next += 1;
            v
        }
        fn small_energy(&mut self) -> i32 {
            self.laplace(0, 0)
        }
        fn one_bit(&mut self) -> bool {
            true
        }
    }

    /// Two bands, one channel, intra, every symbol zero: the energies stay where
    /// they started.
    #[test]
    fn zero_symbols_leave_the_energy_alone() {
        let mut symbols = Scripted::new(vec![0, 0]);
        let mut energy = [0i32; 2];
        decode_coarse_energy(&mut symbols, 3, true, 1, 2, &mut energy);
        assert_eq!(energy, [0, 0]);
    }

    /// Two bands, one channel, intra, a symbol of one in each: the first band is
    /// the symbol alone, the second carries the first through the frequency
    /// coefficient. Hand-computed at Q15: beta_intra is 4915, so 4915 * 1024 >> 15
    /// is 153, which leaves 1024 - 153 = 871 in the running term, and band one is
    /// 871 + 1024 = 1895.
    #[test]
    fn the_frequency_prediction_carries_the_band_below() {
        let mut symbols = Scripted::new(vec![1, 1]);
        let mut energy = [0i32; 2];
        decode_coarse_energy(&mut symbols, 3, true, 1, 2, &mut energy);
        assert_eq!(energy, [1024, 1895]);
    }

    /// A symbol large enough to run past the ceiling is clamped, and one large
    /// enough to run past the floor of the prediction is clamped there too.
    #[test]
    fn the_energy_is_clamped_at_both_ends() {
        let mut high = Scripted::new(vec![100]);
        let mut energy = [0i32; 1];
        decode_coarse_energy(&mut high, 3, true, 1, 1, &mut energy);
        assert_eq!(energy[0], ENERGY_CEILING << ENERGY_FRACTION_BITS);

        let mut low = Scripted::new(vec![-100]);
        let mut energy = [0i32; 1];
        decode_coarse_energy(&mut low, 3, true, 1, 1, &mut energy);
        assert_eq!(energy[0], -(ENERGY_CEILING << ENERGY_FRACTION_BITS));
    }

    /// A previous frame far below the floor is lifted to the floor before it is
    /// predicted from, which is the state the format says a fixed-point decoder
    /// and a floating-point one must agree on.
    #[test]
    fn a_previous_frame_below_the_floor_is_lifted_to_it() {
        let mut symbols = Scripted::new(vec![0]);
        let mut energy = [-200 << ENERGY_FRACTION_BITS];
        decode_coarse_energy(&mut symbols, 3, false, 1, 1, &mut energy);
        // An inter frame predicts from the previous value with the frame size's
        // coefficient: 16384/32768 is one half, so half of the floor.
        assert_eq!(energy[0], (ENERGY_FLOOR << ENERGY_FRACTION_BITS) / 2);
    }

    /// Every entry is a frequency the range decoder has to be able to split, so a
    /// zero would make the symbol unsplittable. A transcription that dropped a
    /// number shows up as a shift rather than a zero, but a corrupted byte does not.
    #[test]
    fn every_probability_leaves_room_to_split_the_symbol() {
        for (size, by_prediction) in COARSE_ENERGY_MODEL.iter().enumerate() {
            for (prediction, entries) in by_prediction.iter().enumerate() {
                for (index, &entry) in entries.iter().enumerate() {
                    assert!(
                        entry != 0,
                        "frame size index {size}, prediction {prediction}, entry {index}"
                    );
                }
            }
        }
    }
}
