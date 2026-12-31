//! Documents: Word, Markdown, plain text and subtitles.

use crate::{
    asr::Lang,
    store::{Kind, Meeting},
};
use anyhow::Result;
use docx_rs::*;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::path::Path;

pub fn stamp(t: f32) -> String {
    let t = t.max(0.0) as u32;
    if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{:02}:{:02}", t / 60, t % 60) }
}

pub fn when(m: &Meeting, ui: Lang) -> String {
    let t = chrono::DateTime::from_timestamp_millis(m.started).unwrap_or_default().with_timezone(&chrono::Local);
    t.format(if ui == Lang::Vi { "%H:%M, %d/%m/%Y" } else { "%Y-%m-%d %H:%M" }).to_string()
}

fn people(m: &Meeting, ui: Lang) -> String {
    m.speakers.iter().map(|s| m.speaker_name(Some(&s.key), ui)).collect::<Vec<_>>().join(", ")
}

/// Consecutive segments of one speaker as one block: (time, name, lines of (text, translation)).
type Block<'a> = (f32, String, Vec<(&'a str, Option<&'a str>)>);

fn blocks(m: &Meeting, ui: Lang) -> Vec<Block<'_>> {
    let mut out: Vec<(Option<&str>, Block)> = vec![];
    for s in &m.segments {
        let line = (s.text.as_str(), s.translation.as_deref());
        match out.last_mut() {
            Some((k, b)) if *k == s.speaker.as_deref() && b.2.len() < 8 => b.2.push(line),
            _ => out.push((
                s.speaker.as_deref(),
                (s.start, m.speaker_name(s.speaker.as_deref(), ui), vec![line]),
            )),
        }
    }
    out.into_iter().map(|b| b.1).collect()
}

pub fn transcript_text(m: &Meeting, ui: Lang) -> String {
    let mut s = String::new();
    for (t, who, lines) in blocks(m, ui) {
        s += &format!("[{}] {who}: {}\n", stamp(t), lines.iter().map(|l| l.0).collect::<Vec<_>>().join(" "));
        if lines.iter().any(|l| l.1.is_some()) {
            s += &format!("    → {}\n", lines.iter().filter_map(|l| l.1).collect::<Vec<_>>().join(" "));
        }
    }
    s
}

pub fn transcript_md(m: &Meeting, ui: Lang) -> String {
    let mut s = format!("# {}\n\n{} | {}\n\n", m.title, when(m, ui), stamp(m.duration));
    for (t, who, lines) in blocks(m, ui) {
        s += &format!("**{who}** `{}`\n\n", stamp(t));
        for (text, tr) in lines {
            s += &format!("{text}\n\n");
            if let Some(tr) = tr {
                s += &format!("> {tr}\n\n");
            }
        }
    }
    s
}

pub fn srt(m: &Meeting) -> String {
    let t = |s: f32| {
        let ms = (s.max(0.0) * 1000.0) as u64;
        format!("{:02}:{:02}:{:02},{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
    };
    let mut out = String::new();
    for (i, s) in m.segments.iter().enumerate() {
        out += &format!("{}\n{} --> {}\n{}\n", i + 1, t(s.start), t(s.end.max(s.start + 0.5)), s.text);
        if let Some(tr) = &s.translation {
            out += &format!("{tr}\n");
        }
        out.push('\n');
    }
    out
}

const FONT: &str = "Calibri";
const GRAY: &str = "6B6B70";

fn base() -> Docx {
    let h = |id: &str, name: &str, size: usize| Style::new(id, StyleType::Paragraph).name(name).size(size).bold();
    Docx::new()
        .default_fonts(RunFonts::new().ascii(FONT).hi_ansi(FONT).east_asia(FONT).cs(FONT))
        .default_size(22)
        .page_margin(PageMargin::new().top(1300).bottom(1300).left(1300).right(1300))
        .add_style(h("Title", "Title", 36))
        .add_style(h("Heading1", "heading 1", 28))
        .add_style(h("Heading2", "heading 2", 25))
        .add_style(h("Heading3", "heading 3", 22))
        .add_abstract_numbering(list(1, "bullet", "•"))
        .add_abstract_numbering(list(2, "decimal", "%1."))
        .add_numbering(Numbering::new(1, 1))
        .add_numbering(Numbering::new(2, 2))
}

fn list(id: usize, format: &str, text: &str) -> AbstractNumbering {
    (0..4).fold(AbstractNumbering::new(id), |a, l| {
        a.add_level(
            Level::new(l, Start::new(1), NumberFormat::new(format), LevelText::new(text), LevelJc::new("left")).indent(
                Some(400 + 400 * l as i32),
                Some(SpecialIndentType::Hanging(300)),
                None,
                None,
            ),
        )
    })
}

fn para() -> Paragraph {
    Paragraph::new().line_spacing(LineSpacing::new().after(100).line(290))
}

fn header(d: Docx, m: &Meeting, ui: Lang) -> Docx {
    let vi = ui == Lang::Vi;
    let row = |k: &str, v: String| {
        para().add_run(Run::new().add_text(format!("{k}: ")).color(GRAY)).add_run(Run::new().add_text(v))
    };
    let mut d = d
        .add_paragraph(Paragraph::new().style("Title").add_run(Run::new().add_text(&m.title)))
        .add_paragraph(row(if vi { "Thời gian" } else { "Date" }, when(m, ui)))
        .add_paragraph(row(if vi { "Thời lượng" } else { "Length" }, stamp(m.duration)));
    if !m.speakers.is_empty() {
        d = d.add_paragraph(row(if vi { "Người tham gia" } else { "Participants" }, people(m, ui)));
    }
    d
}

fn pack(d: Docx, path: &Path) -> Result<()> {
    // written beside and moved, so a document open in Word fails without damaging it
    let tmp = path.with_extension("docx.tmp");
    d.build().pack(std::fs::File::create(&tmp)?)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })?;
    Ok(())
}

pub fn transcript_docx(m: &Meeting, ui: Lang, path: &Path) -> Result<()> {
    let mut d = header(base(), m, ui).add_paragraph(Paragraph::new());
    for (t, who, lines) in blocks(m, ui) {
        d = d.add_paragraph(
            Paragraph::new()
                .keep_next(true)
                .line_spacing(LineSpacing::new().before(160).after(40))
                .add_run(Run::new().add_text(who).bold())
                .add_run(Run::new().add_text(format!("   {}", stamp(t))).color(GRAY).size(18)),
        );
        for (text, tr) in lines {
            d = d.add_paragraph(para().add_run(Run::new().add_text(text)));
            if let Some(tr) = tr {
                d = d.add_paragraph(
                    para().indent(Some(360), None, None, None).add_run(Run::new().add_text(tr).color(GRAY)),
                );
            }
        }
    }
    pack(d, path)
}

pub fn summary_docx(m: &Meeting, ui: Lang, path: &Path) -> Result<()> {
    pack(markdown(header(base(), m, ui), m.summary.as_deref().unwrap_or("")), path)
}

fn markdown(mut d: Docx, md: &str) -> Docx {
    let mut p: Option<Paragraph> = None;
    let (mut bold, mut italic) = (0, 0);
    let mut lists: Vec<bool> = vec![];
    let mut rows: Vec<TableRow> = vec![];
    let mut cells: Vec<TableCell> = vec![];
    let mut head = false;
    let mut in_table = false;
    for e in Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS) {
        match e {
            Event::Start(Tag::Heading { level, .. }) => {
                let s = match level {
                    HeadingLevel::H1 | HeadingLevel::H2 => "Heading1",
                    HeadingLevel::H3 => "Heading2",
                    _ => "Heading3",
                };
                p = Some(Paragraph::new().style(s).keep_next(true).line_spacing(LineSpacing::new().before(280).after(100)));
            }
            Event::Start(Tag::Paragraph) if p.is_none() => p = Some(para()),
            Event::Start(Tag::List(first)) => {
                if let Some(q) = p.take() {
                    d = d.add_paragraph(q);
                }
                lists.push(first.is_some());
            }
            Event::End(TagEnd::List(_)) => {
                lists.pop();
            }
            Event::Start(Tag::Item) => {
                let level = lists.len().saturating_sub(1).min(3);
                let id = if lists.last() == Some(&true) { 2 } else { 1 };
                p = Some(para().numbering(NumberingId::new(id), IndentLevel::new(level)));
            }
            Event::Start(Tag::Table(_)) => {
                in_table = true;
                rows.clear();
            }
            Event::Start(Tag::TableHead) => head = true,
            Event::End(TagEnd::TableHead) => {
                head = false;
                rows.push(TableRow::new(std::mem::take(&mut cells)));
            }
            Event::End(TagEnd::TableRow) => rows.push(TableRow::new(std::mem::take(&mut cells))),
            Event::Start(Tag::TableCell) => p = Some(Paragraph::new().line_spacing(LineSpacing::new().before(50).after(50))),
            Event::End(TagEnd::TableCell) => {
                let mut c = TableCell::new().add_paragraph(p.take().unwrap_or_default());
                if head {
                    c = c.shading(Shading::new().fill("F2F2F4"));
                }
                cells.push(c);
            }
            Event::End(TagEnd::Table) => {
                in_table = false;
                let mut t = Table::new(std::mem::take(&mut rows)).width(9300, WidthType::Dxa);
                for pos in [
                    TableBorderPosition::Top,
                    TableBorderPosition::Bottom,
                    TableBorderPosition::Left,
                    TableBorderPosition::Right,
                    TableBorderPosition::InsideH,
                    TableBorderPosition::InsideV,
                ] {
                    t = t.set_border(TableBorder::new(pos).color("D5D5DA").size(4));
                }
                d = d.add_table(t).add_paragraph(Paragraph::new());
            }
            Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item) if !in_table => {
                if let Some(q) = p.take() {
                    d = d.add_paragraph(q);
                }
            }
            Event::Start(Tag::Strong) => bold += 1,
            Event::End(TagEnd::Strong) => bold -= 1,
            Event::Start(Tag::Emphasis) => italic += 1,
            Event::End(TagEnd::Emphasis) => italic -= 1,
            Event::Text(t) | Event::Code(t) => {
                let mut r = Run::new().add_text(t.as_ref());
                if bold > 0 || head {
                    r = r.bold();
                }
                if italic > 0 {
                    r = r.italic();
                }
                p = Some(p.unwrap_or_else(para).add_run(r));
            }
            Event::TaskListMarker(done) => {
                p = Some(p.unwrap_or_else(para).add_run(Run::new().add_text(if done { "☑ " } else { "☐ " })));
            }
            Event::SoftBreak | Event::HardBreak => {
                p = p.map(|q| q.add_run(Run::new().add_text(" ")));
            }
            _ => {}
        }
    }
    d
}

/// File names in the recording's folder.
pub fn names(ui: Lang, kind: Kind) -> (&'static str, &'static str, &'static str) {
    match (ui, kind) {
        (Lang::Vi, Kind::Meeting) => ("Ghi âm.m4a", "Transcript.docx", "Biên bản.docx"),
        (Lang::Vi, Kind::Translate) => ("Ghi âm.m4a", "Transcript song ngữ.docx", "Tóm tắt.docx"),
        (Lang::En, Kind::Meeting) => ("Audio.m4a", "Transcript.docx", "Minutes.docx"),
        (Lang::En, Kind::Translate) => ("Audio.m4a", "Bilingual transcript.docx", "Summary.docx"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::{sample, temp};

    #[test]
    fn text_formats() {
        let m = sample("Họp");
        assert_eq!(
            transcript_text(&m, Lang::Vi),
            "[00:00] Người nói 1: Chào cả nhà.\n    → Hello everyone.\n[01:05] Người nói 2: Good morning.\n"
        );
        assert!(srt(&m).starts_with("1\n00:00:00,000 --> 00:00:01,400\nChào cả nhà.\nHello everyone.\n\n2\n00:01:05"));
        assert_eq!(stamp(3725.0), "1:02:05");
    }

    #[test]
    fn word_documents_hold_the_text() {
        let dir = temp("export");
        std::fs::create_dir_all(&dir).unwrap();
        let mut m = sample("Họp tuần");
        m.summary = Some("## Quyết định\n\n- **Chốt** lịch\n  - phụ\n\n1. một\n\n| Việc | Ai |\n|---|---|\n| Báo cáo | Lan |\n\nHết.".into());
        for (f, want) in [
            ("t.docx", vec!["Chào cả nhà.", "Hello everyone.", "Người nói 1"]),
            ("s.docx", vec!["Quyết định", "Chốt", "Báo cáo", "Lan", "Hết."]),
        ] {
            let p = dir.join(f);
            if f == "t.docx" { transcript_docx(&m, Lang::Vi, &p) } else { summary_docx(&m, Lang::Vi, &p) }.unwrap();
            let d = read_docx(&std::fs::read(&p).unwrap()).unwrap().json();
            for w in want {
                assert!(d.contains(w), "{f}: {w}");
            }
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
