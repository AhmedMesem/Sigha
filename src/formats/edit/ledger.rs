






use crate::formats::edit::model::Address;


#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fidelity {
    
    Kept,
    
    Moved,
    
    Rewritten,
    
    Dropped,
    
    Refused,
}



#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Feature {
    Comments,
    TrackedChanges,
    Footnotes,
    Endnotes,
    Fields,
    ContentControls,
    Hyperlinks,
    Bookmarks,
    Numbering,
    Sections,
    Columns,
    Styles,
    ThemeFonts,
    EmbeddedFonts,
    Macros,
    Charts,
    SmartArt,
    PivotTables,
    ConditionalFormatting,
    DataValidation,
    NamedRanges,
    Formulas,
    ExternalLinks,
    DigitalSignatures,
    FormFields,
    Attachments,
    EmbeddedMedia,
    AltText,
    CustomXml,
    Protection,
    RevisionIds,
    UnknownParts,
    UnknownElements,
}

impl Feature {
    
    
    pub fn key(self) -> &'static str {
        match self {
            Feature::Comments => "comments",
            Feature::TrackedChanges => "tracked_changes",
            Feature::Footnotes => "footnotes",
            Feature::Endnotes => "endnotes",
            Feature::Fields => "fields",
            Feature::ContentControls => "content_controls",
            Feature::Hyperlinks => "hyperlinks",
            Feature::Bookmarks => "bookmarks",
            Feature::Numbering => "numbering",
            Feature::Sections => "sections",
            Feature::Columns => "columns",
            Feature::Styles => "styles",
            Feature::ThemeFonts => "theme_fonts",
            Feature::EmbeddedFonts => "embedded_fonts",
            Feature::Macros => "macros",
            Feature::Charts => "charts",
            Feature::SmartArt => "smart_art",
            Feature::PivotTables => "pivot_tables",
            Feature::ConditionalFormatting => "conditional_formatting",
            Feature::DataValidation => "data_validation",
            Feature::NamedRanges => "named_ranges",
            Feature::Formulas => "formulas",
            Feature::ExternalLinks => "external_links",
            Feature::DigitalSignatures => "digital_signatures",
            Feature::FormFields => "form_fields",
            Feature::Attachments => "attachments",
            Feature::EmbeddedMedia => "embedded_media",
            Feature::AltText => "alt_text",
            Feature::CustomXml => "custom_xml",
            Feature::Protection => "protection",
            Feature::RevisionIds => "revision_ids",
            Feature::UnknownParts => "unknown_parts",
            Feature::UnknownElements => "unknown_elements",
        }
    }

    fn one(self) -> &'static str {
        match self {
            Feature::Comments => "a comment",
            Feature::TrackedChanges => "a tracked change",
            Feature::Footnotes => "a footnote",
            Feature::Endnotes => "an endnote",
            Feature::Fields => "a field",
            Feature::ContentControls => "a content control",
            Feature::Hyperlinks => "a link",
            Feature::Bookmarks => "a bookmark",
            Feature::Numbering => "a numbered list",
            Feature::Sections => "a section",
            Feature::Columns => "a column layout",
            Feature::Styles => "a style",
            Feature::ThemeFonts => "a theme font",
            Feature::EmbeddedFonts => "an embedded font",
            Feature::Macros => "a macro",
            Feature::Charts => "a chart",
            Feature::SmartArt => "a SmartArt drawing",
            Feature::PivotTables => "a pivot table",
            Feature::ConditionalFormatting => "a conditional format",
            Feature::DataValidation => "a data validation rule",
            Feature::NamedRanges => "a named range",
            Feature::Formulas => "a formula",
            Feature::ExternalLinks => "an external link",
            Feature::DigitalSignatures => "a digital signature",
            Feature::FormFields => "a form field",
            Feature::Attachments => "an attachment",
            Feature::EmbeddedMedia => "embedded audio or video",
            Feature::AltText => "alt text",
            Feature::CustomXml => "a custom XML part",
            Feature::Protection => "a protection setting",
            Feature::RevisionIds => "a revision id",
            Feature::UnknownParts => "a part this editor does not read",
            Feature::UnknownElements => "content this editor does not read",
        }
    }

    fn many(self) -> &'static str {
        match self {
            Feature::Comments => "comments",
            Feature::TrackedChanges => "tracked changes",
            Feature::Footnotes => "footnotes",
            Feature::Endnotes => "endnotes",
            Feature::Fields => "fields",
            Feature::ContentControls => "content controls",
            Feature::Hyperlinks => "links",
            Feature::Bookmarks => "bookmarks",
            Feature::Numbering => "numbered lists",
            Feature::Sections => "sections",
            Feature::Columns => "column layouts",
            Feature::Styles => "styles",
            Feature::ThemeFonts => "theme fonts",
            Feature::EmbeddedFonts => "embedded fonts",
            Feature::Macros => "macros",
            Feature::Charts => "charts",
            Feature::SmartArt => "SmartArt drawings",
            Feature::PivotTables => "pivot tables",
            Feature::ConditionalFormatting => "conditional formats",
            Feature::DataValidation => "data validation rules",
            Feature::NamedRanges => "named ranges",
            Feature::Formulas => "formulas",
            Feature::ExternalLinks => "external links",
            Feature::DigitalSignatures => "digital signatures",
            Feature::FormFields => "form fields",
            Feature::Attachments => "attachments",
            Feature::EmbeddedMedia => "embedded audio or video",
            Feature::AltText => "alt texts",
            Feature::CustomXml => "custom XML parts",
            Feature::Protection => "protection settings",
            Feature::RevisionIds => "revision ids",
            Feature::UnknownParts => "parts this editor does not read",
            Feature::UnknownElements => "pieces of content this editor does not read",
        }
    }
}


#[derive(Clone, Debug, PartialEq)]
pub struct Loss {
    pub feature: Feature,
    pub fidelity: Fidelity,
    pub count: u32,
    
    pub where_: Vec<Address>,
}

impl Loss {
    pub fn new(feature: Feature, fidelity: Fidelity, count: u32) -> Loss {
        Loss { feature, fidelity, count, where_: Vec::new() }
    }

    
    pub fn key(&self) -> String {
        format!("edit_loss_{}", self.feature.key())
    }

    
    pub fn sentence(&self) -> String {
        let one = self.count == 1;
        let what = if one { self.feature.one() } else { self.feature.many() };
        let n = self.count;
        match self.fidelity {
            Fidelity::Kept if one => format!("{what} in this document is kept as it is."),
            Fidelity::Kept => format!("{n} {what} in this document are kept as they are."),
            Fidelity::Moved if one => format!("{what} in this document is moved to where it belongs in the saved file."),
            Fidelity::Moved => format!("{n} {what} in this document are moved to where they belong in the saved file."),
            Fidelity::Rewritten if one => format!("{what} in this document is rebuilt by this editor when it saves."),
            Fidelity::Rewritten => format!("{n} {what} in this document are rebuilt by this editor when it saves."),
            Fidelity::Dropped if one => format!("{what} in this document would not be in the saved file."),
            Fidelity::Dropped => format!("{n} {what} in this document would not be in the saved file."),
            Fidelity::Refused if one => format!("This document carries {what}, and saving it here is refused."),
            Fidelity::Refused => format!("This document carries {n} {what}, and saving it here is refused."),
        }
    }
}


#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ledger {
    losses: Vec<Loss>,
}

impl Ledger {
    pub fn new() -> Ledger {
        Ledger::default()
    }

    
    
    pub fn push(&mut self, feature: Feature, fidelity: Fidelity, count: u32) {
        if count > 0 {
            self.losses.push(Loss::new(feature, fidelity, count));
        }
    }

    pub fn push_where(&mut self, feature: Feature, fidelity: Fidelity, count: u32, where_: Vec<Address>) {
        if count > 0 {
            let mut loss = Loss::new(feature, fidelity, count);
            loss.where_ = where_;
            self.losses.push(loss);
        }
    }

    pub fn get(&self, feature: Feature) -> Option<&Loss> {
        self.losses.iter().find(|l| l.feature == feature)
    }

    pub fn fidelity(&self, feature: Feature) -> Option<Fidelity> {
        self.get(feature).map(|l| l.fidelity)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Loss> {
        self.losses.iter()
    }

    pub fn len(&self) -> usize {
        self.losses.len()
    }

    pub fn is_empty(&self) -> bool {
        self.losses.is_empty()
    }

    
    
    pub fn blocks_save(&self) -> bool {
        self.losses.iter().any(|l| matches!(l.fidelity, Fidelity::Dropped | Fidelity::Refused))
    }

    
    
    pub fn unacknowledged(&self, acknowledged: &[Feature]) -> Vec<&Loss> {
        self.losses
            .iter()
            .filter(|l| matches!(l.fidelity, Fidelity::Dropped | Fidelity::Refused))
            .filter(|l| !acknowledged.contains(&l.feature))
            .collect()
    }

    
    pub fn sentences(&self) -> Vec<String> {
        self.losses.iter().map(Loss::sentence).collect()
    }
}

