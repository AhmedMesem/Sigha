use crate::media::util::{err, Result};
use crate::media::video::h264::slice::{Mmco, RefPicMarking};

#[derive(Debug, Clone)]
pub struct Picture<T> {
    pub frame_num: u32,
    pub poc: i32,
    pub idr: bool,
    
    pub reference: bool,
    
    pub long_term: Option<u32>,
    pub payload: T,
}

impl<T> Picture<T> {
    pub fn is_short_term(&self) -> bool {
        self.reference && self.long_term.is_none()
    }
}

#[derive(Debug)]
pub struct Dpb<T> {
    pub max_refs: usize,
    
    max_frame_num: i64,
    
    pub max_long_term_index: i32,
    pics: Vec<Picture<T>>,
    
    released: Vec<i32>,
}

impl<T> Dpb<T> {
    pub fn new(max_refs: usize, log2_max_frame_num: u32) -> Dpb<T> {
        Dpb {
            max_refs: max_refs.max(1),
            max_frame_num: 1i64 << log2_max_frame_num,
            max_long_term_index: -1,
            pics: Vec::new(),
            released: Vec::new(),
        }
    }

    fn frame_num_wrap(&self, frame_num: u32, current_frame_num: u32) -> i64 {
        let f = frame_num as i64;
        if f > current_frame_num as i64 {
            f - self.max_frame_num
        } else {
            f
        }
    }

    fn position_of_pic_num(&self, pic_num: i64, current_frame_num: u32) -> Option<usize> {
        self.pics
            .iter()
            .position(|p| p.is_short_term() && self.frame_num_wrap(p.frame_num, current_frame_num) == pic_num)
    }

    pub fn held(&self) -> &[Picture<T>] {
        &self.pics
    }

    pub fn released(&self) -> &[i32] {
        &self.released
    }

    pub fn short_term(&self, frame_num: u32) -> Option<&Picture<T>> {
        self.pics.iter().find(|p| p.is_short_term() && p.frame_num == frame_num)
    }

    pub fn long_term(&self, idx: u32) -> Option<&Picture<T>> {
        self.pics.iter().find(|p| p.long_term == Some(idx))
    }

    pub fn insert(&mut self, mut pic: Picture<T>, marking: Option<&RefPicMarking>) -> Result<()> {
        if pic.idr {
            self.flush_into_output();
            self.max_long_term_index = -1;
            pic.long_term = None;
        }
        if let Some(m) = marking {
            if !pic.reference {
                return err("h264: a non-reference picture carries reference marking");
            }
            for op in &m.ops {
                self.apply(op, &mut pic)?;
            }
        }
        if pic.reference && pic.long_term.is_none() {
            self.sliding_window(pic.frame_num);
        }
        self.pics.push(pic);
        Ok(())
    }

    fn apply(&mut self, op: &Mmco, current: &mut Picture<T>) -> Result<()> {
        match *op {
            Mmco::ShortTermUnused { difference_of_pic_nums_minus1 } => {
                let target = self.pic_num_of(current.frame_num, difference_of_pic_nums_minus1);
                match self.position_of_pic_num(target, current.frame_num) {
                    Some(i) => {
                        self.pics.remove(i);
                    }
                    None => {
                        return err(format!(
                            "h264: memory management operation 1 names short-term picture {target}, which is not in the buffer"
                        ))
                    }
                }
            }
            Mmco::LongTermUnused { long_term_pic_num } => {
                self.pics.retain(|p| p.long_term != Some(long_term_pic_num));
            }
            Mmco::ShortTermToLong { difference_of_pic_nums_minus1, long_term_frame_idx } => {
                let target = self.pic_num_of(current.frame_num, difference_of_pic_nums_minus1);
                self.check_long_term_index(long_term_frame_idx)?;
                let at = self.position_of_pic_num(target, current.frame_num);
                if let Some(p) = at.map(|i| &mut self.pics[i]) {
                    p.long_term = Some(long_term_frame_idx);
                } else {
                    return err(format!(
                        "h264: memory management operation 3 names short-term picture {target}, which is not in the buffer"
                    ));
                }
            }
            Mmco::SetMaxLongTermIndex { max_long_term_frame_idx_plus1 } => {
                // The value comes straight from `ue()`, so it is converted rather
                // than cast: a truncation here would change which pictures the
                // buffer keeps.
                self.max_long_term_index = i32::try_from(max_long_term_frame_idx_plus1)
                    .map_err(|_| {
                        crate::media::util::MediaError(
                            "h264: max_long_term_frame_idx_plus1 does not fit i32".into(),
                        )
                    })?
                    - 1;
                self.pics.retain(|p| match p.long_term {
                    Some(i) => i as i32 <= self.max_long_term_index,
                    None => true,
                });
            }
            Mmco::ClearAll { long_term_frame_idx } => {
                self.check_long_term_index(long_term_frame_idx)?;
                self.pics.clear();
                current.long_term = Some(long_term_frame_idx);
            }
            Mmco::CurrentToLong { long_term_frame_idx } => {
                self.check_long_term_index(long_term_frame_idx)?;
                current.long_term = Some(long_term_frame_idx);
            }
        }
        Ok(())
    }

    fn pic_num_of(&self, current_frame_num: u32, difference_minus1: u32) -> i64 {
        current_frame_num as i64 - (difference_minus1 as i64 + 1)
    }

    fn check_long_term_index(&self, idx: u32) -> Result<()> {
        if idx >= 16 {
            return err(format!("h264: long-term frame index {idx} is outside the 16 this build tracks"));
        }
        Ok(())
    }

    fn sliding_window(&mut self, current_frame_num: u32) {
        let refs = self.pics.iter().filter(|p| p.reference).count();
        if refs < self.max_refs {
            return;
        }
        let oldest = self
            .pics
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_short_term())
            .min_by_key(|(_, p)| self.frame_num_wrap(p.frame_num, current_frame_num))
            .map(|(i, _)| i);
        if let Some(i) = oldest {
            self.pics.remove(i);
        }
    }

    pub fn bump(&mut self) -> Vec<Picture<T>> {
        let mut out = Vec::new();
        loop {
            let Some((i, p)) = self
                .pics
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| p.poc)
            else {
                break;
            };
            if p.reference {
                break;
            }
            out.push(self.pics.remove(i));
        }
        self.released.extend(out.iter().map(|p| p.poc));
        out
    }

    pub fn flush(&mut self) -> Vec<Picture<T>> {
        let mut all: Vec<Picture<T>> = std::mem::take(&mut self.pics);
        all.sort_by_key(|p| p.poc);
        self.released.extend(all.iter().map(|p| p.poc));
        all
    }

    fn flush_into_output(&mut self) {
        let mut all: Vec<Picture<T>> = std::mem::take(&mut self.pics);
        all.sort_by_key(|p| p.poc);
        self.released.extend(all.iter().map(|p| p.poc));
    }
}

#[cfg(test)]
mod long_term_index_guards {
    use super::*;

    fn picture(frame_num: u32, long_term: Option<u32>) -> Picture<()> {
        Picture { frame_num, poc: 0, idr: false, reference: true, long_term, payload: () }
    }

    /// `max_long_term_frame_idx_plus1` comes straight from `ue()`, so it is
    /// converted rather than cast: a value that does not fit an i32 is refused
    /// instead of being truncated into a different index.
    #[test]
    fn a_long_term_index_that_does_not_fit_an_i32_is_refused() {
        let mut dpb = Dpb::new(4, 16);
        let mut current = picture(0, None);
        let refused = dpb.apply(
            &Mmco::SetMaxLongTermIndex { max_long_term_frame_idx_plus1: u32::MAX },
            &mut current,
        );
        assert!(refused.is_err(), "u32::MAX does not fit an i32, so it is refused, not truncated");
        assert_eq!(dpb.max_long_term_index, -1, "and the buffer keeps the index it had");
    }

    /// The index the buffer keeps is the one the stream stated, less one, and a
    /// picture above it is released: nothing is truncated on the way in.
    #[test]
    fn the_index_the_buffer_keeps_is_the_one_the_stream_stated() {
        let mut dpb = Dpb::new(4, 16);
        let mut current = picture(0, None);
        dpb.pics.push(picture(1, Some(0)));
        dpb.pics.push(picture(2, Some(2)));
        dpb.apply(
            &Mmco::SetMaxLongTermIndex { max_long_term_frame_idx_plus1: 2 },
            &mut current,
        )
        .expect("two fits an i32");
        assert_eq!(dpb.max_long_term_index, 1, "the buffer keeps the value less one");
        assert_eq!(dpb.pics.len(), 1, "the picture at index 2 is above the bound and is released");
        assert_eq!(dpb.pics[0].long_term, Some(0), "the picture at index 0 stays");
    }
}
