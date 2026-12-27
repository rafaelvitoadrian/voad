//! PDF fonts are only allocated for scripts present in the diagram.
//! F1 remains Courier. F2 is embedded and uses dense CIDs, independent
//! of the font's internal glyph order. F3–F5 use Adobe CJK collections.
use super::*;
use skrifa::{FontRef, MetadataProvider};
const FONT: &[u8] = include_bytes!("../../assets/fonts/DejaVuSans-Bold.ttf");
#[derive(Default)]
pub(super) struct Fonts {
    codes: BTreeMap<char, (usize, u16)>,
    pub(super) resources: String,
}
fn stream(data: &str) -> String {
    format!("<< /Length {} >>\nstream\n{data}\nendstream", data.len())
}
fn cmap(chars: &[(u16, char)]) -> Result<String> {
    let mut out = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n/CMapName /Voad-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    for group in chars.chunks(100) {
        writeln!(out, "{} beginbfchar", group.len())?;
        for &(cid, ch) in group {
            write!(out, "<{cid:04X}> <")?;
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(out, "{unit:04X}")?;
            }
            writeln!(out, ">")?;
        }
        writeln!(out, "endbfchar")?;
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend end");
    Ok(stream(&out))
}
impl Fonts {
    pub(super) fn new(pages: &[Page], objects: &mut Vec<String>) -> Result<Self> {
        let chars = pages
            .iter()
            .flat_map(|p| p.text.iter().flat_map(|(_, _, _, v)| v.chars()))
            .filter(|c| !c.is_ascii())
            .collect::<BTreeSet<_>>();
        let mut fonts = Self::default();
        if chars.is_empty() {
            return Ok(fonts);
        }
        let font = FontRef::new(FONT).map_err(|_| anyhow::anyhow!("Cannot read embedded font."))?;
        let map = font.charmap();
        let mut gids = String::from("0000");
        let mut subsets: [Vec<(u16, char)>; 4] = Default::default();
        for ch in chars {
            let (index, code) = if let Some(glyph) = map.map(ch) {
                write!(gids, "{:04X}", glyph.to_u32())?;
                (0, u16::try_from(subsets[0].len() + 1)?)
            } else {
                let idx = match ch as u32 {
                    0x3000..=0x30ff | 0x31f0..=0x31ff => 1,
                    0x3400..=0x9fff | 0xf900..=0xfaff | 0xff00..=0xffef => 2,
                    0x1100..=0x11ff | 0x3130..=0x318f | 0xac00..=0xd7af => 3,
                    n => anyhow::bail!(
                        "Missing PDF glyph U+{n:04X}. Export SVG or change this character."
                    ),
                };
                (idx, ch as u16)
            };
            subsets[index].push((code, ch));
            fonts.codes.insert(ch, (index + 2, code));
        }
        for (i, subset) in subsets.iter().enumerate() {
            if subset.is_empty() {
                continue;
            }
            let id = objects.len() + 1;
            write!(fonts.resources, " /F{} {id} 0 R", i + 2)?;
            if i == 0 {
                objects.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /DejaVuSans-Bold /Encoding /Identity-H /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",id+1,id+5));
                objects.push(format!("<< /Type /Font /Subtype /CIDFontType2 /BaseFont /DejaVuSans-Bold /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> /FontDescriptor {} 0 R /DW 800 /CIDToGIDMap {} 0 R >>",id+2,id+4));
                objects.push(format!("<< /Type /FontDescriptor /FontName /DejaVuSans-Bold /FontBBox [-1070 -415 1975 1176] /Flags 32 /ItalicAngle 0 /Ascent 928 /Descent -236 /CapHeight 729 /StemV 120 /FontFile2 {} 0 R >>",id+3));
                let mut hex = String::with_capacity(FONT.len() * 2 + 1);
                for b in FONT {
                    write!(hex, "{b:02X}")?;
                }
                objects.push(format!("<< /Length {} /Length1 {} /Filter /ASCIIHexDecode >>\nstream\n{hex}>\nendstream",hex.len()+1,FONT.len()));
                objects.push(format!(
                    "<< /Length {} /Filter /ASCIIHexDecode >>\nstream\n{gids}>\nendstream",
                    gids.len() + 1
                ));
            } else {
                let (base, code, ordering) = match i {
                    1 => ("HeiseiKakuGo-W5", "UniJIS-UTF16-H", "Japan1"),
                    2 => ("STSong-Light", "UniGB-UTF16-H", "GB1"),
                    _ => ("HYGoThic-Medium", "UniKS-UTF16-H", "Korea1"),
                };
                objects.push(format!("<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /{code} /DescendantFonts [{} 0 R] /ToUnicode {} 0 R >>",id+1,id+2));
                objects.push(format!("<< /Type /Font /Subtype /CIDFontType0 /BaseFont /{base} /CIDSystemInfo << /Registry (Adobe) /Ordering ({ordering}) /Supplement 4 >> /DW 1000 >>"));
            }
            objects.push(cmap(subset)?);
        }
        Ok(fonts)
    }
    pub(super) fn text(&self, s: &str, size: f32) -> Result<String> {
        let mut out = String::new();
        let mut run = 0;
        for c in s.chars() {
            let &(font, cid) = self.codes.get(&c).unwrap_or(&(1, 0));
            if run != font {
                if run != 0 {
                    out.push_str(if run == 1 { ") Tj " } else { "> Tj " });
                }
                write!(
                    out,
                    "/F{font} {size:.3} Tf {}",
                    if font == 1 { "(" } else { "<" }
                )?;
                run = font;
            }
            if font == 1 {
                if matches!(c, '(' | ')' | '\\') {
                    out.push('\\');
                }
                out.push(c);
            } else {
                write!(out, "{cid:04X}")?;
            }
        }
        if run != 0 {
            out.push_str(if run == 1 { ") Tj" } else { "> Tj" });
        }
        Ok(out)
    }
}
