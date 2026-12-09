//! H.264 / AVC (ITU-T Rec. H.264 | ISO/IEC 14496-10) bitstream parsing,
//! reconstruction and deblocking, plus `avcC` records and SEI payloads.
//!
//! The implementation follows the ITU-T Rec. H.264 specification
//! (2024-08 edition) only; no external codec source is consulted.
//!
//! Modules and items marked `#[doc(hidden)]` are internal plumbing and
//! may change in any release.

pub(crate) mod bitstream;
pub(crate) mod cabac;
pub(crate) mod cabac_ctx;
pub(crate) mod cavlc;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod deblock;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod decoder;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod dpb_output;
#[doc(hidden)] // internal — frame-threading plumbing
pub mod frame_thread;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod inter_pred;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod intra_pred;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod macroblock_layer;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod mb_address;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod mb_grid;
pub(crate) mod mc;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod mv_deriv;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod nal;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod non_vcl;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod picture;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod poc;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod pps;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod reconstruct;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod ref_list;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod ref_store;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod sample_plane;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod scaling_list;
pub mod sei;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod simd;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod slice_data;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod slice_header;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod sp_transform;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod sps;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod sps_extension;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod subset_sps;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod transform;
#[doc(hidden)] // internal — exposed for tests/fuzz; not part of the stable API
pub mod vui;

pub mod avcc;

/// Codec id constant — matches the historical `"h264"` id used by
/// containers (MKV `V_MPEG4/ISO/AVC`, MP4 `avc1`, AVI `H264`/`X264`).
pub const CODEC_ID_STR: &str = "h264";

