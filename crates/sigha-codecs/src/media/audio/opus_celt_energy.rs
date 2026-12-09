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
