pub mod avcc;
pub mod cabac;
pub mod cabac_i;
pub mod cabac_init;
pub mod cabac_p;
pub mod cabac_res;
pub mod cavlc;
pub mod cavlc_tables;
pub mod deblock;
pub mod decode;
pub mod dpb;
pub mod frame;
pub mod inter_recon;
pub mod intra;
pub mod mb;
pub mod motion;
pub mod nal;
pub mod pps;
pub mod p_slice;
pub mod reconstruct;
pub mod slice;
pub mod transform;
pub mod sps;

/// Every byte taken from a stream is converted here, so the message names the
/// field it came from. It always ends as `Err` and never as a substitute: a
/// substituted value in a decoder is a wrong picture with no error to notice.
pub(crate) fn byte<T>(v: T, what: &str) -> crate::media::util::Result<u8>
where
    T: TryInto<u8>,
{
    v.try_into()
        .map_err(|_| crate::media::util::MediaError(format!("h264: {what} wider than a byte")))
}

/// Every pixel coordinate is converted here, so a position that cannot fit
/// `i32` ends as a named error instead of wrapping into a negative coordinate
/// that reads outside the picture.
pub(crate) fn coord<T>(v: T, what: &str) -> crate::media::util::Result<i32>
where
    T: TryInto<i32>,
{
    v.try_into()
        .map_err(|_| crate::media::util::MediaError(format!("h264: {what} does not fit a coordinate")))
}
