


























pub mod cabac;
pub mod ctu;
pub mod ctx_tables;
pub mod frame;
pub mod intra;
pub mod nal;
pub mod pps;
pub mod residual;
pub mod scan;
pub mod slice;
pub mod sps;
pub mod transform;

use crate::codecs::media::util::Result;


#[derive(Clone, Debug, Default)]
pub struct StreamInfo {
    pub sps: Vec<sps::Sps>,
    pub pps: Vec<pps::Pps>,
    pub vcl_units: usize,
    pub idr_units: usize,
}




pub fn probe(data: &[u8]) -> Result<StreamInfo> {
    let mut info = StreamInfo::default();
    for nal in nal::split_annex_b(data) {
        match nal.kind {
            nal::kind::SPS => info.sps.push(sps::Sps::parse(&nal.rbsp())?),
            nal::kind::PPS => info.pps.push(pps::Pps::parse(&nal.rbsp())?),
            k if k <= 31 => {
                info.vcl_units += 1;
                if nal.is_idr() {
                    info.idr_units += 1;
                }
            }
            _ => {}
        }
    }
    Ok(info)
}
