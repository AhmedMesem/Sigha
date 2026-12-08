//! The manifest reader.
//!
//! Periods, adaptation sets, representations, and the three ways a
//! representation can address its segments: one file with an index, a
//! template with a number or a time, or an explicit list. Attributes are
//! inherited from the adaptation set to the representation, which is where
//! most manifests put the template.

use super::end::{clip, refuse};
use crate::base::refusal::Res;
use crate::formats::xml::{self, El};

/// The most segments this reader will build from one template. A manifest is
/// a document from outside; a hostile one can ask for a billion addresses.
pub const MAX_SEGMENTS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Init {
    pub uri: String,
    pub range: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ListEntry {
    pub uri: String,
    pub range: Option<(u64, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Addressing {
    /// One resource: fetch it whole, or by the index range it declares.
    Base { init: Option<Init>, index_range: Option<(u64, u64)> },
    /// One address per segment, built from a template.
    Template {
        init: Option<Init>,
        timescale: u64,
        start_number: u64,
        duration: Option<u64>,
        /// (time, duration) pairs already expanded from the timeline.
        timeline: Vec<(u64, u64)>,
        media: String,
        count: usize,
    },
    /// One address per segment, listed.
    List { init: Option<Init>, entries: Vec<ListEntry> },
}

impl Addressing {
    pub fn count(&self) -> usize {
        match self {
            Addressing::Base { .. } => 1,
            Addressing::Template { count, .. } => *count,
            Addressing::List { entries, .. } => entries.len(),
        }
    }

    pub fn init(&self) -> Option<&Init> {
        match self {
            Addressing::Base { init, .. } | Addressing::Template { init, .. } | Addressing::List { init, .. } => {
                init.as_ref()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Representation {
    pub id: String,
    pub bandwidth: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub codecs: Vec<String>,
    pub frame_rate: Option<f64>,
    pub mime: String,
    pub lang: Option<String>,
    pub sample_rate: Option<u32>,
    pub channels: Option<u8>,
    /// The address the representation's segment addresses are relative to.
    pub base: String,
    /// The protection scheme the document names, when it names one.
    pub encrypted: Option<String>,
    pub addressing: Addressing,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Manifest {
    /// The whole presentation, when the document declares it.
    pub duration: Option<f64>,
    /// A dynamic presentation is a live stream: it has no last frame.
    pub live: bool,
    pub representations: Vec<Representation>,
}

/// Read a manifest. Bytes, because the document declares its own encoding.
pub fn parse(bytes: &[u8]) -> Res<Manifest> {
    let root = xml::parse(bytes).map_err(|e| refuse(format!("manifest: {e}")))?;
    if root.local() != "MPD" {
        return Err(refuse(format!(
            "manifest: the root element is `<{}>`, not MPD",
            clip(&root.name)
        )));
    }
    let duration = root.attr("mediaPresentationDuration").and_then(iso8601);
    let live = root.attr("type").map(|t| t.eq_ignore_ascii_case("dynamic")).unwrap_or(false);
    if live {
        // A live presentation has no fixed number of segments, so there is no
        // list of addresses to build. It is refused by the caller, which is
        // where the reason belongs: no last frame, nothing to check.
        return Ok(Manifest { duration, live, representations: Vec::new() });
    }
    let mut representations = Vec::new();
    for period in root.elements().filter(|e| e.local() == "Period") {
        let period_seconds = period.attr("duration").and_then(iso8601).or(duration);
        let period_base = base_url(period);
        for set in period.elements().filter(|e| e.local() == "AdaptationSet") {
            let set_tmpl = template_of(set);
            let set_base = base_of(set);
            let set_list = list_of(set);
            let set_mime = set.attr("mimeType").unwrap_or("").to_string();
            let set_protected = protection(set);
            let set_lang = set.attr("lang").map(|s| s.to_string());
            let set_codecs = set.attr("codecs").unwrap_or("").to_string();
            let set_base_url = base_url(set).or_else(|| period_base.clone()).unwrap_or_default();
            for rep in set.elements().filter(|e| e.local() == "Representation") {
                let base = base_url(rep).unwrap_or_else(|| set_base_url.clone());
                representations.push(read_rep(rep, &set_tmpl, &set_base, &set_list, &set_mime, &set_lang, &set_codecs, period_seconds, representations.len(), base, set_protected.clone())?);
            }
        }
    }
    if representations.is_empty() {
        return Err(refuse("manifest: this document lists no representations"));
    }
    Ok(Manifest { duration, live, representations })
}

#[allow(clippy::too_many_arguments)]
fn read_rep(
    rep: &El,
    set_tmpl: &Tmpl,
    set_base: &Base,
    set_list: &[ListEntry],
    set_mime: &str,
    set_lang: &Option<String>,
    set_codecs: &str,
    period_seconds: Option<f64>,
    index: usize,
    base_url: String,
    set_protected: Option<String>,
) -> Res<Representation> {
    let id = rep
        .attr("id")
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("r{index}"));
    let bandwidth = rep.attr("bandwidth").and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    let codecs = match rep.attr("codecs").filter(|c| !c.is_empty()) {
        Some(c) => c.to_string(),
        None => set_codecs.to_string(),
    };
    let mime = rep.attr("mimeType").map(|s| s.to_string()).unwrap_or_else(|| set_mime.to_string());
    let lang = rep.attr("lang").map(|s| s.to_string()).or_else(|| set_lang.clone());

    let tmpl = merge_tmpl(set_tmpl, &template_of(rep));
    let base = merge_base(set_base, &base_of(rep));
    let list = {
        let own = list_of(rep);
        if own.is_empty() { set_list.to_vec() } else { own }
    };

    let addressing = if let Some(media) = tmpl.media.clone() {
        let timescale = tmpl.timescale.unwrap_or(1).max(1);
        let timeline = expand_timeline(&tmpl, period_seconds);
        let count = if !timeline.is_empty() {
            timeline.len()
        } else {
            match (tmpl.duration, period_seconds) {
                (Some(d), Some(secs)) if d > 0 => {
                    let total = (secs * timescale as f64 / d as f64).ceil() as usize;
                    total.min(MAX_SEGMENTS)
                }
                _ => {
                    return Err(refuse(format!(
                        "manifest: representation `{id}` declares a template with no duration and no timeline, so its segment addresses cannot be built"
                    )))
                }
            }
        };
        if count == 0 {
            return Err(refuse(format!("manifest: representation `{id}` builds no segments from its template")));
        }
        if count > MAX_SEGMENTS {
            return Err(refuse(format!(
                "manifest: representation `{id}` asks for {count} segments, over the {MAX_SEGMENTS} this reader will build"
            )));
        }
        Addressing::Template {
            init: tmpl.init.clone().map(|uri| Init { uri, range: None }),
            timescale,
            start_number: tmpl.start.unwrap_or(1),
            duration: tmpl.duration,
            timeline,
            media,
            count,
        }
    } else if !list.is_empty() {
        Addressing::List {
            init: base.init.clone(),
            entries: list,
        }
    } else {
        Addressing::Base { init: base.init.clone(), index_range: base.index_range }
    };

    Ok(Representation {
        id,
        bandwidth,
        width: rep.attr("width").and_then(|v| v.parse().ok()),
        height: rep.attr("height").and_then(|v| v.parse().ok()),
        codecs: codecs.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
        frame_rate: rep.attr("frameRate").and_then(frame_rate),
        mime,
        lang,
        sample_rate: rep.attr("audioSamplingRate").and_then(|v| v.parse().ok()),
        base: base_url,
        encrypted: protection(rep).or(set_protected),
        channels: rep
            .elements()
            .find(|e| e.local() == "AudioChannelConfiguration")
            .and_then(|e| e.attr("value"))
            .and_then(|v| v.parse().ok()),
        addressing,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Tmpl {
    media: Option<String>,
    init: Option<String>,
    timescale: Option<u64>,
    start: Option<u64>,
    duration: Option<u64>,
    timeline: Vec<S>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct S {
    t: Option<u64>,
    d: u64,
    r: i64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Base {
    init: Option<Init>,
    index_range: Option<(u64, u64)>,
}

/// The protection scheme a document names, as the last part of its identifier
/// so the refusal can say `widevine` or `cenc` rather than a URL.
fn protection(el: &El) -> Option<String> {
    let cp = el.child("ContentProtection")?;
    let scheme = cp.attr("schemeIdUri").unwrap_or("");
    let value = cp.attr("value").unwrap_or("");
    let name = if !value.is_empty() && value != "1" { value } else { scheme.rsplit(':').next().unwrap_or(scheme) };
    if name.is_empty() { Some("protected".to_string()) } else { Some(name.to_string()) }
}

/// The address a representation's segments hang off, when the document says.
fn base_url(el: &El) -> Option<String> {
    el.child("BaseURL").map(|b| b.text().trim().to_string()).filter(|s| !s.is_empty())
}

fn template_of(el: &El) -> Tmpl {
    let Some(t) = el.child("SegmentTemplate") else { return Tmpl::default() };
    let mut s = Tmpl {
        media: t.attr("media").map(|v| v.to_string()),
        init: t.attr("initialization").map(|v| v.to_string()),
        timescale: t.attr("timescale").and_then(|v| v.parse().ok()),
        start: t.attr("startNumber").and_then(|v| v.parse().ok()),
        duration: t.attr("duration").and_then(|v| v.parse().ok()),
        timeline: Vec::new(),
    };
    if let Some(tl) = t.child("SegmentTimeline") {
        for e in tl.elements().filter(|e| e.local() == "S") {
            s.timeline.push(S {
                t: e.attr("t").and_then(|v| v.parse().ok()),
                d: e.attr("d").and_then(|v| v.parse().ok()).unwrap_or(0),
                r: e.attr("r").and_then(|v| v.parse().ok()).unwrap_or(0),
            });
        }
    }
    s
}

fn merge_tmpl(set: &Tmpl, own: &Tmpl) -> Tmpl {
    Tmpl {
        media: own.media.clone().or_else(|| set.media.clone()),
        init: own.init.clone().or_else(|| set.init.clone()),
        timescale: own.timescale.or(set.timescale),
        start: own.start.or(set.start),
        duration: own.duration.or(set.duration),
        timeline: if own.timeline.is_empty() { set.timeline.clone() } else { own.timeline.clone() },
    }
}

fn base_of(el: &El) -> Base {
    let Some(b) = el.child("SegmentBase") else { return Base::default() };
    Base {
        init: b.child("Initialization").map(|i| Init {
            uri: i.attr("sourceURL").unwrap_or("").to_string(),
            range: i.attr("range").and_then(range),
        }),
        index_range: b.attr("indexRange").and_then(range),
    }
}

fn merge_base(set: &Base, own: &Base) -> Base {
    Base {
        init: own.init.clone().or_else(|| set.init.clone()),
        index_range: own.index_range.or(set.index_range),
    }
}

fn list_of(el: &El) -> Vec<ListEntry> {
    let Some(l) = el.child("SegmentList") else { return Vec::new() };
    l.elements()
        .filter(|e| e.local() == "SegmentURL")
        .map(|e| ListEntry {
            uri: e.attr("media").unwrap_or("").to_string(),
            range: e.attr("mediaRange").and_then(range),
        })
        .collect()
}

fn expand_timeline(t: &Tmpl, period_seconds: Option<f64>) -> Vec<(u64, u64)> {
    let mut out: Vec<(u64, u64)> = Vec::new();
    let mut at: u64 = 0;
    for s in &t.timeline {
        if let Some(start) = s.t {
            at = start;
        }
        if s.d == 0 {
            continue;
        }
        if s.r >= 0 {
            for _ in 0..=s.r {
                if out.len() >= MAX_SEGMENTS {
                    return out;
                }
                out.push((at, s.d));
                at = at.saturating_add(s.d);
            }
        } else {
            // A negative repeat means "until the end of the period". Without a
            // period length there is nothing to fill to, so one entry is built
            // and the rest of the document decides.
            let timescale = t.timescale.unwrap_or(1).max(1) as f64;
            let end = period_seconds.map(|s| (s * timescale) as u64).unwrap_or(at + s.d);
            while at + s.d <= end && out.len() < MAX_SEGMENTS {
                out.push((at, s.d));
                at = at.saturating_add(s.d);
            }
        }
    }
    out
}

/// Build one segment address from a template.
pub fn expand(media: &str, rep_id: &str, number: u64, time: u64, bandwidth: u64) -> String {
    let mut out = String::with_capacity(media.len() + 16);
    let bytes = media.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$'
            && let Some(close) = media[i + 1..].find('$').map(|p| i + 1 + p)
        {
            let body = &media[i + 1..close];
            let (name, width) = match body.split_once('%') {
                Some((n, w)) => (n, w.trim_end_matches('d').parse::<usize>().ok()),
                None => (body, None),
            };
            let value = match name {
                "RepresentationID" => Some(rep_id.to_string()),
                "Number" => Some(number.to_string()),
                "Time" => Some(time.to_string()),
                "Bandwidth" => Some(bandwidth.to_string()),
                "" => Some("$".to_string()),
                _ => None,
            };
            match value {
                Some(v) => {
                    match width {
                        Some(w) => out.push_str(&format!("{v:0>w$}")),
                        None => out.push_str(&v),
                    }
                    i = close + 1;
                    continue;
                }
                None => {
                    out.push('$');
                    i += 1;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn range(s: &str) -> Option<(u64, u64)> {
    let (a, b) = s.split_once('-')?;
    let start: u64 = a.trim().parse().ok()?;
    let end: u64 = b.trim().parse().ok()?;
    if end < start {
        return None;
    }
    Some((end - start + 1, start))
}

fn frame_rate(s: &str) -> Option<f64> {
    match s.split_once('/') {
        Some((n, d)) => {
            let n: f64 = n.trim().parse().ok()?;
            let d: f64 = d.trim().parse().ok()?;
            if d == 0.0 { None } else { Some(n / d) }
        }
        None => s.trim().parse().ok(),
    }
}

/// `PT1H2M3.5S`, and the day part nobody uses but everybody allows.
pub fn iso8601(s: &str) -> Option<f64> {
    let t = s.trim();
    let t = t.strip_prefix("P")?;
    let (days, rest) = match t.split_once('T') {
        Some((d, r)) => (d, r),
        None => (t, ""),
    };
    let mut total = 0.0f64;
    if let Some(d) = days.strip_suffix('D') {
        total += d.trim().parse::<f64>().ok()? * 86_400.0;
    }
    let mut num = String::new();
    for c in rest.chars() {
        if c.is_ascii_digit() || c == '.' {
            num.push(c);
            continue;
        }
        let v: f64 = num.parse().ok()?;
        num.clear();
        total += match c {
            'H' => v * 3600.0,
            'M' => v * 60.0,
            'S' => v,
            _ => return None,
        };
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEMPLATE: &str = r#"<?xml version="1.0"?>
<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" mediaPresentationDuration="PT0H1M0.000S" type="static">
  <Period duration="PT0H1M0.000S">
    <AdaptationSet mimeType="video/mp4" segmentAlignment="true">
      <SegmentTemplate timescale="1000" duration="6000" startNumber="1" media="v/$RepresentationID$/seg-$Number%05d$.m4s" initialization="v/$RepresentationID$/init.mp4"/>
      <Representation id="v0" bandwidth="4600000" width="1920" height="1080" codecs="avc1.640028" frameRate="30000/1001"/>
      <Representation id="v1" bandwidth="2900000" width="1280" height="720" codecs="avc1.4d401f" frameRate="30"/>
    </AdaptationSet>
  </Period>
</MPD>
"#;

    const TIMELINE: &str = r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011" mediaPresentationDuration="PT12S">
  <Period>
    <AdaptationSet mimeType="audio/mp4" lang="ar">
      <Representation id="a0" bandwidth="128000" codecs="mp4a.40.2" audioSamplingRate="44100">
        <SegmentTemplate timescale="44100" media="a/$Time$.m4s" initialization="a/init.mp4">
          <SegmentTimeline>
            <S t="0" d="132300" r="3"/>
          </SegmentTimeline>
        </SegmentTemplate>
        <AudioChannelConfiguration schemeIdUri="urn:mpeg:dash:23003:3:audio_channel_configuration:2011" value="2"/>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>
"#;

    const BASE: &str = r#"<MPD xmlns="urn:mpeg:dash:schema:mpd:2011">
  <Period>
    <AdaptationSet mimeType="video/mp4">
      <Representation id="v0" bandwidth="1000000" width="640" height="360" codecs="avc1.42e01e">
        <SegmentBase indexRange="820-1400">
          <Initialization sourceURL="v0.mp4" range="0-819"/>
        </SegmentBase>
      </Representation>
    </AdaptationSet>
  </Period>
</MPD>
"#;

    #[test]
    fn a_template_is_inherited_from_the_adaptation_set_and_counts_its_segments() {
        let m = parse(TEMPLATE.as_bytes()).expect("manifest");
        assert_eq!(m.duration, Some(60.0));
        assert_eq!(m.representations.len(), 2);
        let r = &m.representations[0];
        assert_eq!(r.id, "v0");
        assert_eq!((r.width, r.height), (Some(1920), Some(1080)));
        assert!((r.frame_rate.unwrap() - 29.970_029).abs() < 1e-4);
        match &r.addressing {
            Addressing::Template { media, count, start_number, timescale, init, .. } => {
                assert_eq!(*count, 10);
                assert_eq!(*start_number, 1);
                assert_eq!(*timescale, 1000);
                assert_eq!(init.as_ref().unwrap().uri, "v/$RepresentationID$/init.mp4");
                assert_eq!(expand(media, "v0", 7, 0, 0), "v/v0/seg-00007.m4s");
            }
            other => panic!("expected a template, got {other:?}"),
        }
    }

    #[test]
    fn a_timeline_with_a_repeat_expands_to_one_entry_per_segment() {
        let m = parse(TIMELINE.as_bytes()).expect("manifest");
        let r = &m.representations[0];
        assert_eq!(r.lang.as_deref(), Some("ar"));
        assert_eq!(r.channels, Some(2));
        assert_eq!(r.sample_rate, Some(44100));
        match &r.addressing {
            Addressing::Template { timeline, count, media, .. } => {
                assert_eq!(*count, 4);
                assert_eq!(timeline[3], (3 * 132_300, 132_300));
                assert_eq!(expand(media, "a0", 0, timeline[1].0, 0), "a/132300.m4s");
            }
            other => panic!("expected a template, got {other:?}"),
        }
    }

    #[test]
    fn a_base_representation_carries_its_index_range_and_init() {
        let m = parse(BASE.as_bytes()).expect("manifest");
        match &m.representations[0].addressing {
            Addressing::Base { init, index_range } => {
                assert_eq!(*index_range, Some((581, 820)));
                let i = init.as_ref().unwrap();
                assert_eq!(i.uri, "v0.mp4");
                assert_eq!(i.range, Some((820, 0)));
            }
            other => panic!("expected a base, got {other:?}"),
        }
    }

    #[test]
    fn a_document_whose_root_is_not_a_manifest_is_refused_and_names_the_root() {
        let e = parse(b"<html><body>no</body></html>").unwrap_err();
        assert!(e.message().contains("<html>"), "{}", e.message());
    }

    #[test]
    fn a_template_with_no_duration_and_no_timeline_is_refused_by_representation() {
        let doc = r#"<MPD><Period><AdaptationSet><Representation id="v9" bandwidth="1">
            <SegmentTemplate media="s/$Number$.m4s"/>
        </Representation></AdaptationSet></Period></MPD>"#;
        let e = parse(doc.as_bytes()).unwrap_err();
        assert!(e.message().contains("v9"), "{}", e.message());
        assert!(e.message().contains("no duration"), "{}", e.message());
    }

    #[test]
    fn iso_durations_parse_with_and_without_hours() {
        assert_eq!(iso8601("PT1H2M3.5S"), Some(3723.5));
        assert_eq!(iso8601("PT12S"), Some(12.0));
        assert_eq!(iso8601("P1DT1S"), Some(86_401.0));
        assert_eq!(iso8601("nonsense"), None);
    }
}
