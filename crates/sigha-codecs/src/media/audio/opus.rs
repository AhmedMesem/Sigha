use super::AudioBuffer;
use crate::media::util::{err, Result};

pub fn decode(_d: &[u8]) -> Result<AudioBuffer> {
    err("opus: this build reads the packet framing and has no CELT, SILK or hybrid layer, so it decodes no Opus stream")
}

/// The Opus path, which refuses: this is the fixture that proves the refusal
/// fires and says which layer is missing, rather than the file being read as
/// something else.
///
/// The page is built here rather than committed, for the reason the 140-byte
/// CID-keyed CFF and the 138-byte TIFF are built in their tests: a page written
/// next to its assertion says which field each one depends on, and no Opus file
/// exists in this tree to borrow.
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing, clippy::panic)]
#[cfg(test)]
mod opus_fixture {
    use super::*;

    /// The Ogg page checksum: CRC-32 with polynomial 0x04c11db7, most
    /// significant bit first, initial value zero, checksum bytes zeroed while it
    /// is computed.
    ///
    /// Written out here instead of calling the reader's own function, so a page
    /// this test builds does not depend on the reader agreeing with itself about
    /// what the checksum is. If the two disagreed, the page would be refused for
    /// its checksum and the test would say so.
    fn ogg_crc(page: &[u8]) -> u32 {
        let mut crc: u32 = 0;
        for &b in page {
            crc ^= (b as u32) << 24;
            for _ in 0..8 {
                crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
            }
        }
        crc
    }

    /// One Ogg page holding one packet, with a correct checksum.
    fn page(serial: u32, header_type: u8, packet: &[u8]) -> Vec<u8> {
        assert!(packet.len() < 255, "one lacing value carries the packet");
        let mut p = Vec::new();
        p.extend_from_slice(b"OggS");
        p.push(0); // version
        p.push(header_type);
        p.extend_from_slice(&0u64.to_le_bytes()); // granule
        p.extend_from_slice(&serial.to_le_bytes());
        p.extend_from_slice(&0u32.to_le_bytes()); // page sequence
        p.extend_from_slice(&0u32.to_le_bytes()); // checksum, filled below
        p.push(1); // one segment
        p.push(packet.len() as u8);
        p.extend_from_slice(packet);
        let crc = ogg_crc(&p);
        p[22..26].copy_from_slice(&crc.to_le_bytes());
        p
    }

    /// An Opus identification header: the magic, version 1, two channels, a
    /// 48000 Hz input rate, and the fields the format defines after it.
    fn opus_head() -> Vec<u8> {
        let mut h = Vec::new();
        h.extend_from_slice(b"OpusHead");
        h.push(1); // version
        h.push(2); // channels
        h.extend_from_slice(&312u16.to_le_bytes()); // pre-skip
        h.extend_from_slice(&48000u32.to_le_bytes()); // input sample rate
        h.extend_from_slice(&0i16.to_le_bytes()); // output gain
        h.push(0); // channel mapping family
        h
    }

    #[test]
    fn an_opus_stream_is_refused_by_name_and_says_which_layer_is_missing() {
        let ogg = page(1, 0x02, &opus_head());
        // Through the door the audio route uses, not the function alone: a
        // refusal that is never reached is a sentence nobody sees, and calling
        // decode() here would pass even if the route stopped choosing Opus.
        let e = crate::media::audio::read_bytes(&ogg)
            .err()
            .unwrap_or_else(|| panic!("this build decodes no Opus stream"));
        let said = e.to_string();
        assert!(said.contains("Opus"), "the refusal names Opus: {said}");
        assert!(said.contains("CELT") && said.contains("SILK"), "it names the layers: {said}");
        assert!(said.contains("hybrid"), "it names the third mode: {said}");
        // And the function on its own says the same thing, so the sentence is
        // the decoder's own and not something the route made up.
        assert_eq!(said, decode(&ogg).expect_err("refused").to_string());
    }

    #[test]
    fn the_opus_refusal_is_reached_by_the_packet_and_not_by_any_ogg() {
        // A page whose first packet is not an Opus header must not get the Opus
        // sentence: that is the difference between recognising a stream and
        // refusing every stream in the container.
        let not_opus = page(1, 0x02, b"\x01vorbis\x00\x00\x00\x00");
        let said = crate::media::audio::read_bytes(&not_opus)
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(!said.contains("no CELT"), "the Opus sentence belongs to Opus alone: {said}");
        assert_ne!(said, decode(&page(1, 0x02, &opus_head())).unwrap_err().to_string());
    }
}
