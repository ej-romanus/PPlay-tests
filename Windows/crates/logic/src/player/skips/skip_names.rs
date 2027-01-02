//! Finds openings, recaps and credits among a film's own chapters, by their names in many languages.

use std::sync::LazyLock;

use unicode_normalization::{UnicodeNormalization, is_nfc};

use super::{SkipKind, SkipPart};
use crate::player::Chapter;
use crate::player::pattern::Pattern;

pub struct SkipNames;

impl SkipNames {
    pub fn parts(chapters: &[Chapter]) -> Vec<SkipPart> {
        let length = chapters.last().map_or(0.0, |last| last.end);
        chapters.iter().filter_map(|chapter| {
            if !(chapter.length() > 2.0 && chapter.length() <= 600.0) { return None }
            let named = SkipNames::kind(&chapter.title)?;
            // Plain "Credits" near the start are the opening ones.
            let kind = if named == SkipKind::Credits && chapter.start < length * 0.25 { SkipKind::Opening } else { named };
            (chapter.length() <= 240.0 || kind == SkipKind::Credits).then(|| agreed(kind, chapter))
        }).collect()
    }

    /// Openings and endings on television last 90 seconds, and discs of anime mark them without a name.
    pub fn unnamed(chapters: &[Chapter], length: f64, known: &[SkipPart]) -> Vec<SkipPart> {
        if length <= 600.0 || !chapters.iter().all(|chapter| chapter.title.is_empty()) { return Vec::new() }
        let mut found: Vec<SkipPart> = Vec::new();
        for chapter in chapters.iter().filter(|chapter| (87.0..=93.0).contains(&chapter.length())) {
            let kind = if chapter.start < length * 0.4 { SkipKind::Opening } else if chapter.start > length * 0.6 { SkipKind::Credits } else { continue };
            if known.iter().chain(&found).any(|part| part.kind == kind && part.is_sure) { continue }
            found.push(agreed(kind, chapter));
        }
        found
    }

    pub fn kind(title: &str) -> Option<SkipKind> {
        let whole: String;
        let title = if is_nfc(title) { title } else { whole = title.nfc().collect(); &whole };
        if title.is_empty() || NEVER.is_in(title) { return None }
        PATTERNS.iter().find(|(_, pattern)| pattern.is_in(title)).map(|(kind, _)| *kind)
    }
}

fn agreed(kind: SkipKind, chapter: &Chapter) -> SkipPart { SkipPart { is_sure: true, is_agreed: true, ..SkipPart::new(kind, chapter.start, chapter.end) } }

/// Scenes that only sound like it.
static NEVER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(concat!(
    r"(?:post|after|pre|before)[ ._-]*(?:the[ ._-]*)?(?:credits?|op(?:ening)?|ed|ending|intro|titles?)\b|credits? scene|cold open",
    r"|(?:opening|closing|ending) (?:scene|night|day)|no (?:op|ed|intro)\b",
)));

static PATTERNS: LazyLock<[(SkipKind, Pattern); 4]> = LazyLock::new(|| [
    (SkipKind::Opening, Pattern::new(concat!(
        r"(?<![\p{L}\d])(?:op(?:ening)?[ ._-]*\d*|intro(?:duction|ductie|duktion)?|theme[ _-]*(?:song|music)|main[ _-]*titles?",
        r"|title[ _-]*(?:sequence|card)|apertura|cabecera|ouverture|abertura|vorspann|titelsequenz|g[eé]n[eé]rique(?![ _-]*(?:de[ _-]*)?fin)",
        r"|sigla(?![ _-]*(?:finale|di[ _-]*coda|conclusiva))|czo[lł][oó]wka|a[cç][iı]l[iı][sş]|jenerik|опенинг|оупенинг|заставка|интро",
        r"|вступление|(?:начальные|вступительные)[ _-]*титры)(?![\p{L}\d])|^\W*(?:theme|titles)\W*$|オープニング|主題歌|片头|片頭|오프닝",
    ))),
    (SkipKind::Recap, Pattern::new(concat!(
        r"(?<![\p{L}\d])(?:recap|previously(?: on)?|previous episode|resumen|anteriormente|resumo|r[eé]sum[eé]|pr[eé]c[eé]demment|riassunto",
        r"|r[uü]ckblick|was bisher geschah|ранее|рекап|краткое содержание|в предыдущ(?:ей|их) сери(?:и|ях))(?![\p{L}\d])",
        r"|前回のあらすじ|あらすじ|前情提要|지난 이야기",
    ))),
    (SkipKind::Credits, Pattern::new(concat!(
        r"(?<![\p{L}\d])(?:ed[ ._-]*\d*|ending[ ._-]*\d*|outro|(?:end|closing)[ _-]*(?:credits|titles)|credits|abspann|nachspann|encerramento",
        r"|cr[eé]ditos|cierre|g[eé]n[eé]rique[ _-]*(?:de[ _-]*)?fin|sigla[ _-]*(?:finale|di[ _-]*coda|conclusiva)|titoli di coda|aftiteling",
        r"|napisy ko[nń]cowe|kapan[iı][sş]|эндинг|(?:финальные|заключительные|конечные)?[ _-]*титры)(?![\p{L}\d])|エンディング|片尾|엔딩",
    ))),
    (SkipKind::Preview, Pattern::new(concat!(
        r"(?<![\p{L}\d])(?:preview|next[ _-]*(?:episode|time)|eyecatch|vorschau|avance|pr[eé]via|anteprima|aper[cç]u|prochain [eé]pisode",
        r"|pr[oó]ximo (?:episodio|epis[oó]dio)|анонс|превью|в следующей серии)(?![\p{L}\d])|次回予告|予告|下集预告|下集預告|预告|예고",
    ))),
]);
