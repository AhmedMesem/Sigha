//! This crate's integration tests as one binary.
//!
//! Each file under `tests/` used to be its own test binary, and every binary
//! linked the whole crate: 114 of them across the workspace, and on 11 December
//! that linking was 35-47 s of every suite shard's step. The files that can share
//! a process are modules of this binary now.
//!
//! Nothing moved and nothing was deleted: `
#[path = "decode_reference.rs"]
mod decode_reference;

#[path = "h264_cabac_p_dc_coded.rs"]
mod h264_cabac_p_dc_coded;

#[path = "h264_p_partition_neighbour.rs"]
mod h264_p_partition_neighbour;

#[path = "h264_terminate_ctx.rs"]
mod h264_terminate_ctx;

#[path = "h264_transform_8x8.rs"]
mod h264_transform_8x8;

#[path = "mpeg4_part2_fixtures.rs"]
mod mpeg4_part2_fixtures;

#[path = "mpeg4_picture_ceiling.rs"]
mod mpeg4_picture_ceiling;

#[path = "ocr_model_units.rs"]
mod ocr_model_units;

#[path = "scalar_path.rs"]
mod scalar_path;
