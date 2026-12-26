use ab_glyph::{Font, FontRef, GlyphId, PxScale, ScaleFont, VariableFont};
use anyhow::{Result, anyhow};
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

pub struct Face {
    pub(crate) font: FontRef<'static>,
    upem: f32,
    height: f32,

    known: RefCell<Known>,
}

pub(crate) struct Ink {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub cov: Vec<u8>,
}

pub(crate) const SUBPIXELS: f32 = 4.0;

const GLYPHS_KEPT: usize = 16_384;

#[derive(Default)]
struct Known {
    chars: HashMap<char, (GlyphId, f32)>,

    inks: HashMap<u32, (f32, f32)>,

    glyphs: HashMap<(u16, u32, u8, u8), Option<Rc<Ink>>>,
}

impl Face {
    fn new(data: &'static [u8], index: u32, weight: f32) -> Result<Self> {
        let mut font = FontRef::try_from_slice_and_index(data, index)
            .map_err(|e| anyhow!("parse font: {e}"))?;
        font.set_variation(b"wght", weight);
        let upem = font
            .units_per_em()
            .ok_or_else(|| anyhow!("font has no units-per-em"))?;
        let height = font.height_unscaled();
        Ok(Face {
            font,
            upem,
            height,
            known: RefCell::new(Known::default()),
        })
    }

    pub(crate) fn glyph(&self, ch: char, scale: PxScale) -> (GlyphId, f32) {
        let (id, advance) = *self.known.borrow_mut().chars.entry(ch).or_insert_with(|| {
            let id = self.font.glyph_id(ch);
            (id, self.font.h_advance_unscaled(id))
        });
        (id, advance * scale.x / self.height)
    }

    pub(crate) fn ink_of(&self, id: GlyphId, scale: PxScale, qx: u8, qy: u8) -> Option<Rc<Ink>> {
        let key = (id.0, scale.x.to_bits(), qx, qy);
        if let Some(ink) = self.known.borrow().glyphs.get(&key) {
            return ink.clone();
        }
        let at = ab_glyph::point(qx as f32 / SUBPIXELS, qy as f32 / SUBPIXELS);
        let ink = self
            .font
            .outline_glyph(id.with_scale_and_position(scale, at))
            .map(|og| {
                let b = og.px_bounds();
                let (w, h) = (b.width() as u32, b.height() as u32);
                let mut cov = vec![0u8; (w * h) as usize];
                og.draw(|gx, gy, c| {
                    cov[(gy * w + gx) as usize] = (c.clamp(0.0, 1.0) * 255.0).round() as u8
                });
                Rc::new(Ink {
                    x: b.min.x as i32,
                    y: b.min.y as i32,
                    w,
                    h,
                    cov,
                })
            });
        let mut known = self.known.borrow_mut();
        if known.glyphs.len() >= GLYPHS_KEPT {
            known.glyphs.clear();
        }
        known.glyphs.insert(key, ink.clone());
        ink
    }

    pub fn scale(&self, em_px: f32) -> PxScale {
        PxScale::from(em_px * self.height / self.upem)
    }

    pub fn has(&self, ch: char) -> bool {
        self.font.glyph_id(ch).0 != 0
    }

    pub fn ink(&self, em_px: f32) -> (f32, f32) {
        if let Some(&ink) = self.known.borrow().inks.get(&em_px.to_bits()) {
            return ink;
        }
        let ink = self.bounds('中', em_px);
        self.known.borrow_mut().inks.insert(em_px.to_bits(), ink);
        ink
    }

    pub fn line(&self, em_px: f32) -> (f32, f32) {
        let k = em_px / self.upem;
        (
            -self.font.ascent_unscaled() * k,
            -self.font.descent_unscaled() * k,
        )
    }

    pub fn cap(&self, em_px: f32) -> f32 {
        -self.bounds('H', em_px).0
    }

    pub fn ink_span(&self, text: &str, em_px: f32) -> (f32, f32) {
        let scale = self.scale(em_px);
        let scaled = self.font.as_scaled(scale);
        let k = em_px / self.upem;
        let (mut pen, mut prev, mut span) = (0.0, None, (f32::MAX, f32::MIN));
        for ch in text.chars() {
            let (id, advance) = self.glyph(ch, scale);
            if let Some(p) = prev {
                pen += scaled.kern(p, id);
            }
            if let Some(o) = self.font.outline(id) {
                span = (
                    span.0.min(pen + o.bounds.min.x * k),
                    span.1.max(pen + o.bounds.max.x * k),
                );
            }
            pen += advance;
            prev = Some(id);
        }
        span
    }

    fn bounds(&self, ch: char, em_px: f32) -> (f32, f32) {
        let glyph = self
            .font
            .glyph_id(ch)
            .with_scale_and_position(self.scale(em_px), ab_glyph::point(0.0, 0.0));
        let og = self
            .font
            .outline_glyph(glyph)
            .unwrap_or_else(|| panic!("font has no outline for {ch:?}"));
        let b = og.px_bounds();
        (b.min.y, b.max.y)
    }
}

pub struct Weights {
    pub title: f32,
    pub heading: f32,
    pub label: f32,
    pub body: f32,
    pub value: f32,
    pub badge: f32,
    pub status: f32,
    pub strong: f32,
    pub speed: f32,
    pub display: f32,
}

pub const STOCK_WEIGHTS: Weights = Weights {
    title: 322.0,
    heading: 365.0,
    label: 370.0,
    body: 315.0,
    value: 320.0,
    badge: 505.0,
    status: 485.0,
    strong: 545.0,
    speed: 680.0,
    display: 480.0,
};

pub struct Fonts {
    pub title: Face,

    pub heading: Face,

    pub label: Face,

    pub body: Face,

    pub value: Face,
    pub badge: Face,
    pub status: Face,

    pub strong: Face,

    pub speed: Face,

    pub display: Face,

    pub mono: Face,

    pub info: FontInfo,

    pub mono_info: FontInfo,
    data: &'static [u8],
    index: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontInfo {
    pub family: String,
    pub version: String,

    pub copyright: Option<String>,
}

impl FontInfo {
    fn read(data: &[u8], index: u32) -> Result<FontInfo> {
        let face = ttf_parser::Face::parse(data, index).map_err(|e| anyhow!("parse font: {e}"))?;
        let name = |id: u16| -> Option<String> {
            face.names()
                .into_iter()
                .filter(|n| n.name_id == id && n.is_unicode())
                .find_map(|n| n.to_string())
        };
        let needed = |id: u16| name(id).ok_or_else(|| anyhow!("the font names no entry {id}"));
        let version = needed(ttf_parser::name_id::VERSION)?;
        Ok(FontInfo {
            family: needed(ttf_parser::name_id::FAMILY)?,

            version: version.trim_prefix("Version ").to_string(),
            copyright: name(ttf_parser::name_id::COPYRIGHT_NOTICE),
        })
    }
}

fn leak(path: &Path) -> Result<&'static [u8]> {
    let bytes = std::fs::read(path).map_err(|e| anyhow!("read font {}: {e}", path.display()))?;
    Ok(Box::leak(bytes.into_boxed_slice()))
}

impl Fonts {
    pub fn load(path: impl AsRef<Path>, index: u32, mono: impl AsRef<Path>) -> Result<Self> {
        Self::load_with(path, index, mono, &STOCK_WEIGHTS)
    }

    pub fn load_with(
        path: impl AsRef<Path>,
        index: u32,
        mono: impl AsRef<Path>,
        w: &Weights,
    ) -> Result<Self> {
        let data = leak(path.as_ref())?;
        let mono_data = leak(mono.as_ref())?;
        let face = |wght: f32| Face::new(data, index, wght);
        Ok(Fonts {
            title: face(w.title)?,
            heading: face(w.heading)?,
            label: face(w.label)?,
            body: face(w.body)?,
            value: face(w.value)?,
            badge: face(w.badge)?,
            status: face(w.status)?,
            strong: face(w.strong)?,
            speed: face(w.speed)?,
            display: face(w.display)?,

            mono: Face::new(mono_data, 0, 400.0)?,
            info: FontInfo::read(data, index)?,
            mono_info: FontInfo::read(mono_data, 0)?,
            data,
            index,
        })
    }

    pub fn face(&self, weight: f32) -> Result<Face> {
        Face::new(self.data, self.index, weight)
    }

    pub fn axes(&self) -> Vec<(String, f32, f32, f32)> {
        self.title
            .font
            .variations()
            .into_iter()
            .map(|a| {
                (
                    String::from_utf8_lossy(&a.tag).into_owned(),
                    a.min_value,
                    a.default_value,
                    a.max_value,
                )
            })
            .collect()
    }
}

#[cfg(test)]
pub(crate) fn bundled() -> Fonts {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../resources/fonts");
    Fonts::load(
        format!("{dir}/MiSansVF.ttf"),
        0,
        format!("{dir}/KirkMono-Regular.ttf"),
    )
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_as_tall_as_the_stock_search_fields_cursor() {
        let f = bundled();
        let em = 16.9 * 3.0;
        let (ink_top, ink_bottom) = f.heading.ink(em);
        let (top, bottom) = f.heading.line(em);
        assert!(
            (ink_bottom - ink_top - 47.0).abs() <= 2.0,
            "ink {ink_top}..{ink_bottom}"
        );
        assert!((bottom - top - 69.0).abs() <= 2.0, "line {top}..{bottom}");
    }
}
