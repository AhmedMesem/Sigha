











#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub x: f32,
    pub end_x: f32,
    pub y: f32,
    pub size: f32,
    pub text: String,
    
    pub rot: bool,
    
    
    pub blank_after: bool,
    
    
    pub blank_before: bool,
    
    
    
    
    pub hidden: bool,
}



#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub number: u32,
    pub width: f32,
    pub height: f32,
    
    pub rotate: i32,
    pub runs: Vec<Run>,
    
    pub rules: Vec<Rule>,
}






#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rule {
    
    pub horizontal: bool,
    
    pub at: f32,
    
    pub from: f32,
    pub to: f32,
    
    pub width: f32,
}

impl Rule {
    pub fn len(&self) -> f32 {
        self.to - self.from
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 0.0
    }
}








pub const SLOPE_SHARE: f32 = 0.002;


pub const MERGE_TOLERANCE: f32 = 0.7;


const MIN_RULE_LENGTH: f32 = 0.5;



pub const BAR_MAX_THICKNESS: f32 = 2.5;


pub fn mul(m: &[f32; 6], n: [f32; 6]) -> [f32; 6] {
    [
        m[0] * n[0] + m[1] * n[2],
        m[0] * n[1] + m[1] * n[3],
        m[2] * n[0] + m[3] * n[2],
        m[2] * n[1] + m[3] * n[3],
        m[4] * n[0] + m[5] * n[2] + n[4],
        m[4] * n[1] + m[5] * n[3] + n[5],
    ]
}



pub fn push_rule(rules: &mut Vec<Rule>, a: (f32, f32), b: (f32, f32), width: f32) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let level = dy.abs() <= SLOPE_SHARE * dx.abs();
    let upright = dx.abs() <= SLOPE_SHARE * dy.abs();
    if level && dx.abs() >= MIN_RULE_LENGTH {
        rules.push(Rule {
            horizontal: true,
            at: (a.1 + b.1) / 2.0,
            from: a.0.min(b.0),
            to: a.0.max(b.0),
            width: dy.abs().max(width),
        });
    } else if upright && dy.abs() >= MIN_RULE_LENGTH {
        rules.push(Rule {
            horizontal: false,
            at: (a.0 + b.0) / 2.0,
            from: a.1.min(b.1),
            to: a.1.max(b.1),
            width: dx.abs().max(width),
        });
    }
}



pub fn merge_rules(rules: &mut Vec<Rule>) {
    let mut out: Vec<Rule> = Vec::new();
    for horiz in [true, false] {
        let mut seg: Vec<Rule> = rules.iter().copied().filter(|r| r.horizontal == horiz).collect();
        seg.sort_by(|a, b| {
            a.at.partial_cmp(&b.at)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.from.partial_cmp(&b.from).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut merged: Vec<Rule> = Vec::new();
        for r in seg {
            let tol = MERGE_TOLERANCE;
            let mut hit = false;
            for m in merged.iter_mut().rev() {
                if (m.at - r.at).abs() > tol {
                    continue;
                }
                if r.from <= m.to + tol && r.to >= m.from - tol {
                    m.from = m.from.min(r.from);
                    m.to = m.to.max(r.to);
                    m.width = m.width.max(r.width);
                    hit = true;
                    break;
                }
            }
            if !hit {
                merged.push(r);
            }
        }
        out.extend(merged);
    }
    *rules = out;
}

