use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

pub struct Frame {
    pub canvas: Canvas,
    pub hits: Vec<Hit>,
    pub title: &'static str,
    pub back: bool,

    pub header: bool,

    pub content_top: f32,

    pub hero: Option<HeroArt>,

    pub pattern: Option<(f32, f32, f32)>,

    pub bg: Rgba,

    pub rows: Option<Rows>,

    pub pinned: Option<Pinned>,

    pub fold: Option<Fold>,

    pub scrollback: Option<(Rect, f32)>,

    pub dock: Option<Dock>,

    pub caret: Option<widgets::Caret>,

    pub button: Option<(widgets::Glyph, Action)>,
}

pub struct Dock {
    pub canvas: Canvas,

    pub hits: Vec<Hit>,
}

pub struct Rows {
    pub edges: Vec<f32>,
    pub action: Option<fn(usize) -> Action>,
}

impl Rows {
    pub fn count(&self) -> usize {
        self.edges.len() - 1
    }

    pub fn bottom(&self) -> f32 {
        *self.edges.last().expect("a list has its top edge at least")
    }

    pub fn at(&self, y: f32) -> Option<usize> {
        if y < self.edges[0] || y >= self.bottom() {
            return None;
        }
        Some(self.edges.partition_point(|&e| e <= y) - 1)
    }

    pub fn within(&self, y0: f32, y1: f32) -> std::ops::Range<usize> {
        let first = self.edges.partition_point(|&e| e <= y0).saturating_sub(1);
        let end = self.edges.partition_point(|&e| e < y1).min(self.count());
        first.min(end)..end
    }

    pub fn rect(&self, i: usize, w: f32) -> Rect {
        Rect::new(0.0, self.edges[i], w, self.edges[i + 1] - self.edges[i])
    }
}

pub struct Pinned {
    pub canvas: Canvas,
    pub top: f32,

    pub hits: Vec<Hit>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    pub bar: Rect,

    pub hint: &'static str,

    pub span: f32,
}

impl Fold {
    pub fn shown(&self, offset: f32) -> Option<Rect> {
        let h = self.bar.h - offset.max(0.0);
        (h > 0.0).then(|| Rect {
            y: self.bar.y - offset.min(0.0),
            h,
            ..self.bar
        })
    }

    pub fn levels(&self, t: &Theme, offset: f32) -> (f32, f32) {
        let along = offset.max(0.0) / t.m.dp(FOLD_FADE_DP);
        ((2.0 - along).clamp(0.0, 1.0), (1.0 - along).clamp(0.0, 1.0))
    }

    pub fn draw(&self, out: &mut Canvas, t: &Theme, words: &Canvas, offset: f32) {
        let Some(r) = self.shown(offset) else { return };
        let (bar, level) = self.levels(t, offset);
        widgets::search_bar(out, t, r, bar);

        let sink = r.y + r.h / 2.0 - (self.bar.y + self.bar.h / 2.0);
        out.lay(
            words,
            self.bar.x.floor() as i32,
            (self.bar.y.floor() + sink).round() as i32,
            level,
        );
    }

    pub fn lift(&self, offset: f32) -> f32 {
        if offset < 0.0 {
            offset
        } else {
            (offset - self.span).max(0.0)
        }
    }

    pub fn settle(&self, scroll: f32) -> f32 {
        match scroll {
            s if s <= 0.0 || s >= self.span => s,
            s if s < self.span * FOLD_SETTLE => 0.0,
            _ => self.span,
        }
    }
}

pub struct HeroArt {
    pub wordmark: Sprite,
    pub version: Sprite,
    pub author: Sprite,
    pub runs: Vec<Vec<Run>>,
}

impl Frame {
    pub fn new(
        t: &Theme,
        canvas: Canvas,
        hits: Vec<Hit>,
        title: &'static str,
        content_top: f32,
    ) -> Frame {
        Frame {
            canvas,
            hits,
            title,
            back: true,
            header: true,
            content_top,
            hero: None,
            pattern: None,
            bg: t.pal.bg,
            rows: None,
            pinned: None,
            fold: None,
            scrollback: None,
            dock: None,
            caret: None,
            button: None,
        }
    }

    pub fn shown(&self, r: Rect, offset: f32) -> Option<Rect> {
        match &self.fold {
            Some(fold) if fold.bar == r => fold.shown(offset),
            _ => Some(Rect {
                y: r.y - offset,
                ..r
            }),
        }
    }

    pub fn title_lift(&self, offset: f32) -> f32 {
        self.fold.as_ref().map_or(offset, |f| f.lift(offset))
    }

    pub fn settle(&self, scroll: f32) -> f32 {
        self.fold.as_ref().map_or(scroll, |f| f.settle(scroll))
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if let Some(h) = self.hits.iter().rev().find(|h| h.rect.contains(x, y)) {
            return Some(*h);
        }
        let rows = self.rows.as_ref()?;
        let action = rows.action?;
        let i = rows.at(y)?;
        Some(Hit {
            rect: rows.rect(i, self.canvas.w as f32),
            action: action(i),
        })
    }

    pub fn height(&self, t: &Theme) -> f32 {
        let h = self.canvas.h as f32;
        let h = self
            .rows
            .as_ref()
            .map_or(h, |r| h.max((r.bottom() + t.m.bottom_margin).ceil()));
        h + self.dock.as_ref().map_or(0.0, |d| d.canvas.h as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_bar_pulled_down_past_the_top_comes_down_whole_with_its_title() {
        let fold = Fold {
            bar: Rect::new(36.0, 503.0, 1128.0, 131.0),
            hint: "",
            span: 169.0,
        };
        assert_eq!(
            fold.shown(-30.0),
            Some(Rect::new(36.0, 533.0, 1128.0, 131.0))
        );
        assert_eq!(fold.lift(-30.0), -30.0);
        assert_eq!(
            fold.shown(31.0),
            Some(Rect::new(36.0, 503.0, 1128.0, 100.0))
        );
        assert_eq!(fold.shown(131.0), None);
        assert_eq!((fold.lift(150.0), fold.lift(200.0)), (0.0, 31.0));
    }

    #[test]
    fn rows_are_found_by_where_they_lie() {
        let rows = Rows {
            edges: vec![100.0, 352.0, 682.0, 934.0],
            action: Some(Action::OpenEntry),
        };
        assert_eq!(rows.count(), 3);
        assert_eq!(rows.at(99.0), None);
        assert_eq!(rows.at(100.0), Some(0));
        assert_eq!(rows.at(352.0), Some(1));
        assert_eq!(rows.at(933.0), Some(2));
        assert_eq!(rows.at(934.0), None);
        assert_eq!(rows.within(0.0, 100.0), 0..0);
        assert_eq!(rows.within(0.0, 101.0), 0..1);
        assert_eq!(rows.within(351.0, 700.0), 0..3);
        assert_eq!(rows.within(700.0, 5000.0), 2..3);
        assert_eq!(rows.within(934.0, 5000.0), 3..3);
    }
}
