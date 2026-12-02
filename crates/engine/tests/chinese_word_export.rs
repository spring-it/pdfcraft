use std::sync::Arc;

use craft_zip::{Archive, Limits};
use pdfcraft_engine::{Session, compare::OfficeFormat};
use pdfcraft_testkit::Pdf;

/// Older readers export these PDFs correctly because they use the predefined character
/// collections when the font's own Unicode map is missing or has only some of its glyphs.
#[test]
fn word_preserves_editable_chinese_from_predefined_cmaps() {
    let mixed = b"1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfchar <D6D0> <83EF> endbfchar\n";
    let embedded = b"/CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 0 >> def
/CMapName /Custom-GB1 def /CMapType 1 def
1 begincodespacerange <0000> <FFFF> endcodespacerange
2 begincidchar <0100> 4559 <0101> 3795 endcidchar";
    let embedded_partial = b"1 begincodespacerange <0000> <FFFF> endcodespacerange\n1 beginbfchar <0100> <83EF> endbfchar\n";
    for (encoding, ordering, font, codes, to_unicode, expected) in [
        ("/GBK-EUC-H", "GB1", "STSong-Light", "D6D0CEC4B2E2CAD4A3BAB7C9D0D0D7CAC1CF", None, "中文测试：飞行资料"),
        ("/GBK-EUC-H", "GB1", "STSong-Light", "41424320D6D0CEC4", None, "ABC 中文"),
        ("/GBK-EUC-H", "GB1", "STSong-Light", "D6D0CEC4", Some(mixed.as_slice()), "華文"),
        ("/UniGB-UCS2-H", "GB1", "STSong-Light", "4E2D65876D4B8BD5", None, "中文测试"),
        ("/B5pc-H", "CNS1", "MSung-Light", "C163C5E9A4A4A4E5A147ADB8A6E6B8EAAEC6", None, "繁體中文：飛行資料"),
        ("/Identity-H", "GB1", "STSong-Light", "11CF0ED3", None, "中文"),
        ("9 0 R", "GB1", "STSong-Light", "01000101", None, "中文"),
        ("9 0 R", "GB1", "STSong-Light", "01000101", Some(embedded_partial.as_slice()), "華文"),
        // A stream without any CID entries is not Identity-H: do not invent its text.
        ("10 0 R", "GB1", "STSong-Light", "11CF0ED3", None, ""),
    ] {
        let unicode_ref = if to_unicode.is_some() { "/ToUnicode 8 0 R" } else { "" };
        let pdf = Pdf::new()
            .obj("<< /Type /Catalog /Pages 2 0 R >>")
            .obj("<< /Type /Pages /Kids [3 0 R] /Count 1 >>")
            .obj("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>")
            .stream("", format!("BT /F1 18 Tf 36 790 Td <{codes}> Tj ET").as_bytes())
            .obj(&format!("<< /Type /Font /Subtype /Type0 /BaseFont /{font} /Encoding {encoding} /DescendantFonts [6 0 R] {unicode_ref} >>"))
            .obj(&format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{font} /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement 0 >> /DW 1000 /FontDescriptor 7 0 R >>"))
            .obj(&format!("<< /Type /FontDescriptor /FontName /{font} /Flags 4 /Ascent 880 /Descent -120 /CapHeight 750 /StemV 80 /ItalicAngle 0 /FontBBox [-250 -250 1200 1100] >>"))
            .stream("", to_unicode.unwrap_or_default())
            .stream("", embedded)
            .stream("", b"1 begincodespacerange <0000> <FFFF> endcodespacerange")
            .build();
        let mut session = Session::new();
        let id = session.open("cjk.pdf", None, Arc::new(pdf), None).unwrap();
        let word = session.get(id).unwrap().export_office(OfficeFormat::Docx);
        let mut zip = Archive::open(&word, Limits { max_entries: 100, max_total_bytes: 1 << 20 }).unwrap();
        let xml = String::from_utf8(zip.read("word/document.xml", 1 << 20).unwrap().unwrap()).unwrap();
        // Adobe GB1 gives its space an en-space glyph. Compare inter-word spacing as whitespace;
        // the Han characters and their order must match exactly.
        let plain_spaces: String = xml.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).collect();
        let text_present = xml.contains("<w:t>") || xml.contains("<w:t ");
        if expected.is_empty() {
            assert!(!text_present, "{encoding}: unresolved font encoding must not produce guessed text");
        } else {
            assert!(text_present && plain_spaces.contains(expected), "{encoding}: {expected:?} not editable in {xml}");
        }
    }
}
