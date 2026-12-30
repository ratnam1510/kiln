//! A thought in the transcript, drawn in braille dots: live, slow weather seen
//! through an ordered dither; finished, a small chart; opened, the same bars laid
//! down beside its steps. The website draws the same thing in `web/dots.js`.

use crate::theme::{Pal, mix};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use unicode_width::UnicodeWidthStr;

/// Bars in a chart, one dot wide each.
const CHART: usize = 28;
/// Dots a chart is high: two rows of braille.
const HIGH: usize = 8;
const CHART_CELLS: usize = CHART / 2;
/// Text of an open thought starts here, past its rail.
const RAIL: usize = 7;
/// Seconds the field takes to pack into its chart, and its name to appear.
pub const LAND_S: f32 = 0.9;
pub const OPEN_S: f32 = 0.74;
pub const SHUT_S: f32 = 0.56;
pub const WARM_S: f32 = 0.16;
/// The field of a still picture (motion off).
pub const STILL: f32 = 2.2;

/// Where a finished thought is in its motion. At rest every field but `ms` is empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    /// How long it was thought, in ms (0: not known).
    pub ms: u32,
    /// How far open, while it is opening or closing.
    pub p: Option<f32>,
    /// Seconds since it landed, and the clock of the field it lands from.
    pub land: Option<(f32, f32)>,
    /// Steps under the pointer, and how warm.
    pub warm: Vec<(usize, f32)>,
}

impl Look {
    /// Changes whenever the picture does.
    pub fn sig(&self) -> u64 {
        let mut h = self.ms as u64;
        let mut add = |v: u32| h = (h ^ v as u64).wrapping_mul(0x100000001b3).rotate_left(17);
        if let Some(p) = self.p {
            add(p.to_bits() | 1 << 31);
        }
        if let Some((a, b)) = self.land {
            add(a.to_bits());
            add(b.to_bits());
        }
        for (s, k) in &self.warm {
            add(*s as u32 + 1);
            add(k.to_bits());
        }
        h
    }
}

fn smooth(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

fn ease(a: f32) -> f32 {
    let a = a.clamp(0.0, 1.0);
    if a < 0.5 { 4.0 * a * a * a } else { 1.0 - (2.0 - 2.0 * a).powi(3) / 2.0 }
}

fn bump(d: f32, w: f32) -> f32 {
    (-(d * d) / (w * w)).exp()
}

fn weather(x: f32, y: f32, t: f32) -> f32 {
    let t = t * 1.7;
    0.54 + 0.24 * (x * 0.19 + t * 0.55 + (y * 0.5 + t * 0.4).sin() * 1.2).sin()
        + 0.2 * (x * 0.083 - t * 0.31 + y * 0.27).sin()
        + 0.13 * (x * 0.43 + y * 0.62 + t * 0.8).sin()
}

/// Above its own threshold a dot is lit, so shade goes from a sparse lattice to solid ink.
fn lit(x: usize, y: usize, v: f32) -> bool {
    const BAYER: [u8; 16] = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
    v > (BAYER[(y & 3) * 4 + (x & 3)] as f32 + 0.5) / 16.0
}

/// A sheet of dots, two by four to a cell.
struct Dots {
    cells: usize,
    rows: usize,
    /// Ink and warmth of each dot.
    at: Vec<(f32, f32)>,
}

impl Dots {
    fn new(cells: usize, rows: usize) -> Dots {
        Dots { cells, rows, at: vec![(0.0, 0.0); cells * 2 * rows * 4] }
    }

    fn put(&mut self, x: f32, y: f32, ink: f32, warm: f32) {
        let (x, y) = (x.round(), y.round());
        if x < 0.0 || y < 0.0 || x >= (self.cells * 2) as f32 || y >= (self.rows * 4) as f32 || ink < 0.3 {
            return;
        }
        let d = &mut self.at[y as usize * self.cells * 2 + x as usize];
        *d = (d.0.max(ink), d.1.max(warm));
    }

    /// The glyph of a cell and its colour, or nothing where no dot is lit.
    fn cell(&self, cx: usize, cy: usize, pal: &Pal, shade: bool) -> Option<(char, Color)> {
        const BIT: [[u8; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
        let (mut bits, mut n, mut ink, mut warm) = (0u8, 0, 0.0f32, 0.0f32);
        for (y, row) in BIT.iter().enumerate() {
            for (x, bit) in row.iter().enumerate() {
                let (a, w) = self.at[(cy * 4 + y) * self.cells * 2 + cx * 2 + x];
                if a > 0.0 {
                    bits |= bit;
                    n += 1;
                    ink = ink.max(a);
                    warm = warm.max(w);
                }
            }
        }
        if n == 0 {
            return None;
        }
        // A dot has no shade of its own in a terminal: thin places are drawn dimmer instead.
        let base = if shade { mix(pal.dim, pal.ink, smooth((n as f32 - 1.0) / 5.0)) } else { pal.ink };
        Some((char::from_u32(0x2800 + bits as u32)?, mix(pal.ground, mix(base, pal.signal, warm), ink)))
    }
}

/// One row of cells that text and dots share; what is put last lies on top.
struct Row(Vec<(String, Style)>);

impl Row {
    fn new(w: usize) -> Row {
        Row(vec![(" ".into(), Style::new()); w])
    }

    fn text(&mut self, mut x: usize, line: &Line<'static>, fade: f32, pal: &Pal) {
        for s in &line.spans {
            let st = match s.style.fg {
                Some(c) if fade < 1.0 => s.style.fg(mix(pal.ground, c, fade)),
                _ => s.style,
            };
            for g in s.styled_graphemes(Style::new()).map(|g| g.symbol.to_string()).collect::<Vec<_>>() {
                let w = g.width();
                if w == 0 {
                    continue;
                }
                if x + w > self.0.len() {
                    return;
                }
                self.0[x] = (g, st);
                for c in &mut self.0[x + 1..x + w] {
                    *c = (String::new(), st);
                }
                x += w;
            }
        }
    }

    fn dots(&mut self, d: &Dots, y: usize, pal: &Pal, shade: bool) {
        for x in 0..d.cells.min(self.0.len()) {
            if let Some((ch, c)) = d.cell(x, y, pal, shade) {
                // Half of a wide letter cannot stay behind.
                if self.0[x].0.is_empty() && x > 0 {
                    self.0[x - 1].0 = " ".into();
                }
                if self.0.get(x + 1).is_some_and(|n| n.0.is_empty()) {
                    self.0[x + 1].0 = " ".into();
                }
                self.0[x] = (ch.to_string(), Style::new().fg(c));
            }
        }
    }

    fn line(self, lead: &str) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = Vec::new();
        if !lead.is_empty() {
            spans.push(Span::raw(lead.to_string()));
        }
        let end = self.0.iter().rposition(|c| c.0 != " ").map_or(0, |i| i + 1);
        for (s, st) in self.0.into_iter().take(end) {
            match spans.last_mut() {
                Some(l) if l.style == st => l.content.to_mut().push_str(&s),
                _ => spans.push(Span::styled(s, st)),
            }
        }
        Line::from(spans)
    }
}

/// The shape of a thought: how long its words run, from beginning to end, evened out.
fn profile(text: &str) -> [usize; CHART] {
    let words: Vec<f32> = text.split_whitespace().map(|w| w.chars().count().min(12) as f32).collect();
    let raw: Vec<f32> = (0..CHART).map(|i| words.get((2 * i + 1) * words.len() / (2 * CHART)).copied().unwrap_or(1.0)).collect();
    let even: Vec<f32> = (0..CHART as isize)
        .map(|i| {
            let near = |j: isize| raw[(i + j).clamp(0, CHART as isize - 1) as usize];
            (near(-2) + 2.0 * near(-1) + 3.0 * near(0) + 2.0 * near(1) + near(2)) / 9.0
        })
        .collect();
    let low = even.iter().copied().fold(f32::MAX, f32::min);
    let span = even.iter().copied().fold(0.0, f32::max) - low;
    std::array::from_fn(|i| {
        let edge = (0.55 + i.min(CHART - 1 - i) as f32 * 0.12).min(1.0);
        let v = if span > 0.4 { (even[i] - low) / span } else { 0.5 + 0.4 * (i as f32 * 0.5).sin() };
        ((2.0 + 6.0 * v) * edge).round().clamp(1.0, HIGH as f32) as usize
    })
}

/// A thought as `(title, detail)` steps. Nothing it says is left out.
fn steps(raw: &str) -> Vec<(String, String)> {
    let clean = raw.trim();
    if clean.is_empty() {
        return vec![("Thought".into(), String::new())];
    }
    let mut parts: Vec<&str> = clean.split("\n\n").map(str::trim).filter(|s| !s.is_empty()).collect();
    if parts.len() == 1 && clean.contains('\n') {
        parts = clean.lines().map(str::trim).filter(|s| !s.is_empty()).collect();
    }
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    parts
        .into_iter()
        .map(|p| {
            let p = p.trim_start_matches(['#', ' ']).replace("**", "");
            for sep in ["\n", ". "] {
                if let Some((head, rest)) = p.split_once(sep)
                    && head.trim().chars().count() <= 68
                {
                    return (head.trim().to_string(), flat(rest));
                }
            }
            let all = flat(&p);
            // Too long for a title: it is simply what was thought.
            if all.chars().count() > 68 { (String::new(), all) } else { (all, String::new()) }
        })
        .collect()
}

fn field_cells(w: usize) -> usize {
    w.saturating_sub(12).clamp(1, 60)
}

/// The dots of the live field at `t`; `grown` is how far it has spread, `ripple` seconds since a thought was finished.
fn field(cells: usize, t: f32, grown: f32, ripple: Option<f32>) -> Dots {
    let mut d = Dots::new(cells, HIGH / 4);
    let n = cells * 2 - 1;
    let head = n as f32 * (1.0 - (1.0 - grown.clamp(0.0, 1.0)).powi(3));
    for x in 0..n {
        let near = head - x as f32;
        if near <= 0.0 {
            break;
        }
        let wave = ripple.map_or(0.0, |r| bump(n as f32 - x as f32 - r * n as f32 * 0.6, 7.0) * (1.0 - r / 3.2).max(0.0));
        let lean = 0.3 * wave - 0.34 * bump(near, 7.0);
        for y in 0..HIGH {
            if lit(x, y, weather(x as f32, y as f32, t) + lean) {
                d.put(x as f32, y as f32, 1.0, 0.0);
            }
        }
    }
    // Now: the one warm column everything is written from.
    for y in 0..HIGH {
        d.put(head, y as f32, 0.45 + 0.55 * smooth(0.62 + 0.6 * (y as f32 * 0.75 - t * 2.6).sin()), 1.0);
    }
    d
}

/// A thought being had: its field, and the end of what it says.
pub fn live(text: &str, w: usize, pal: &Pal, t: f32, grown: f32, ripple: Option<f32>, tail: impl Fn(&str, usize) -> String) -> Vec<Line<'static>> {
    let cells = field_cells(w);
    let d = field(cells, t, grown, ripple);
    let name = Line::from(Span::styled("Thinking", Style::new().fg(pal.ink).add_modifier(Modifier::BOLD)));
    let mut out: Vec<Line> = (0..HIGH / 4)
        .map(|y| {
            let mut r = Row::new(w);
            if y == 0 {
                r.text(cells + 2, &name, 1.0, pal);
            }
            r.dots(&d, y, pal, true);
            r.line("")
        })
        .collect();
    let end = tail(text, w.saturating_sub(2));
    if !end.trim().is_empty() {
        out.push(Line::from(Span::styled(end, Style::new().fg(pal.dim).add_modifier(Modifier::ITALIC))));
    }
    out
}

fn name(ms: u32, open: bool) -> String {
    let s = ms / 1000;
    let took = match s {
        0 => String::new(),
        1..=59 => format!(" for {s}s"),
        _ if s % 60 == 0 => format!(" for {}m", s / 60),
        _ => format!(" for {}m {}s", s / 60, s % 60),
    };
    format!("Thought{took} {}", if open { "▾" } else { "▸" })
}

/// What an open thought says, line by line, with the step each line belongs to.
fn page(text: &str, w: usize, pal: &Pal) -> Vec<(usize, Line<'static>)> {
    let mut out = Vec::new();
    for (i, (title, detail)) in steps(text).into_iter().enumerate() {
        if i > 0 {
            out.push((i - 1, Line::default()));
        }
        for (s, st) in [(title, Style::new().fg(pal.ink).add_modifier(Modifier::BOLD)), (detail, Style::new().fg(pal.dim))] {
            if !s.is_empty() {
                out.extend(crate::md::wrap(&[Span::styled(s, st)], w.max(8), Span::raw(""), Span::raw("")).into_iter().map(|l| (i, l)));
            }
        }
    }
    out
}

/// Under the pointer: the name of a thought, not one of its steps.
pub const NAME: usize = usize::MAX;

/// The step a row of an open thought belongs to (row 0, its name, belongs to none).
pub fn step_of_row(text: &str, w: usize, lead: usize, pal: &Pal, row: usize) -> Option<usize> {
    page(text, w.saturating_sub(lead + RAIL), pal).get(row.checked_sub(1)?).map(|(s, _)| *s)
}

/// A thought that has been had.
pub fn render(text: &str, open: bool, look: &Look, w: usize, lead: &str, pal: &Pal) -> Vec<Line<'static>> {
    let w = w.saturating_sub(lead.len());
    let p = look.p.unwrap_or(if open { 1.0 } else { 0.0 });
    let bold = Style::new().fg(pal.ink).add_modifier(Modifier::BOLD);
    // Too narrow for a picture: its name, and its words.
    let slim = w < CHART_CELLS + 14;
    if slim && p < 1.0 {
        return vec![Line::from(Span::styled(format!("{lead}{}", name(look.ms, false)), bold))];
    }
    let bars = profile(text);
    if p <= 0.0 {
        let mut d = Dots::new(if look.land.is_some() { field_cells(w) } else { CHART_CELLS }, HIGH / 4);
        let mut shown = f32::MAX;
        let k = look.warm.iter().find(|(s, _)| *s == NAME).map_or(0.0, |(_, k)| *k);
        match look.land {
            Some((since, at)) => {
                land(&mut d, &bars, since, at);
                shown = (since - 0.45) / 0.4;
            }
            None => {
                for (b, &h) in bars.iter().enumerate() {
                    for r in 0..h {
                        d.put(b as f32, (HIGH - 1 - r) as f32, 1.0, k);
                    }
                }
            }
        }
        let x = CHART_CELLS + 2;
        let (title, detail) = steps(text).swap_remove(0);
        let gist = if title.is_empty() { detail } else { title };
        let said = [(name(look.ms, false), bold), (crate::menu::fit(&gist, w - x), Style::new().fg(pal.dim))];
        return said
            .into_iter()
            .enumerate()
            .map(|(y, (s, st))| {
                let mut r = Row::new(w);
                r.dots(&d, y, pal, look.land.is_some());
                // Its name is written in from the left as the last dots settle.
                let n = s.chars().count() as f32;
                let edge = shown * (n + 4.0);
                for (i, c) in s.chars().enumerate() {
                    let k = ((edge - i as f32) / 4.0).clamp(0.0, 1.0);
                    if k > 0.05 {
                        let at = x + s.chars().take(i).collect::<String>().width();
                        r.text(at, &Line::from(Span::styled(c.to_string(), st)), k, pal);
                    }
                }
                r.line(lead)
            })
            .collect();
    }

    let page = page(text, w.saturating_sub(RAIL), pal);
    let full = page.len() + 1;
    let rows = (2.0 + (full as f32 - 2.0) * smooth(p / 0.9)).round().max(2.0) as usize;
    let mut d = Dots::new(CHART_CELLS.min(w), rows);
    let slots = page.len() * 2;
    // Every bar of the chart has a place to go: many share one in a short thought, and a long one splits them.
    let n = slots.max(CHART);
    let warm = |slot: usize| {
        let step = page[slot / 2].0;
        look.warm.iter().find(|(s, _)| *s == step).map_or(0.0, |(_, k)| *k)
    };
    let foot = HIGH as f32 - 1.0;
    let deep = ((full * 4) as f32 - HIGH as f32 - 2.0).max(6.0);
    for i in 0..n {
        const LAG: f32 = 0.55;
        let u = ease(p * (1.0 + LAG) - LAG * i as f32 / (n - 1) as f32);
        let v = 1.0 - u;
        let (b, slot) = (i * CHART / n, i * slots / n);
        // Down off the baseline, round along the bottom, and up the left side to its place.
        let x = b as f32 * (v * v * v + 3.0 * v * v * u);
        let y = v * v * v * foot + 3.0 * v * u * (foot + deep * (0.55 + 0.45 * i as f32 / n as f32)) + u * u * u * (4 + slot * 2) as f32;
        let (sn, cs) = (-std::f32::consts::FRAC_PI_2 * v).sin_cos();
        let k = if p >= 1.0 { warm(slot) } else { 0.0 };
        let long = bars[b] + usize::from(k > 0.5);
        for r in 0..long {
            d.put(x + cs * r as f32, y + sn * r as f32, 1.0, k);
        }
        // Warm bars are joined at their ends, so the run reads as one shape.
        if k > 0.5 && (i + 1) * slots / n == slot + 1 && slot + 1 < slots && warm(slot + 1) > 0.5 {
            d.put((bars[((i + 1) * CHART / n).min(CHART - 1)].max(bars[b])) as f32, y + 1.0, 1.0, k);
        }
    }
    let slide = ((CHART_CELLS + 2) as f32 * (1.0 - smooth((p - 0.1) / 0.6))).round() as usize;
    (0..rows)
        .map(|y| {
            let mut r = Row::new(w);
            if y == 0 {
                r.text(slide, &Line::from(Span::styled(name(look.ms, p > 0.5), bold)), 1.0, pal);
            } else if let Some((step, l)) = page.get(y - 1) {
                let fade = smooth((p - 0.35 - 0.35 * y as f32 / full as f32) / 0.3);
                let k = look.warm.iter().find(|(s, _)| s == step).map_or(0.0, |(_, k)| *k);
                if fade > 0.05 {
                    let mut l = l.clone();
                    if k > 0.0 {
                        for s in &mut l.spans {
                            s.style.fg = s.style.fg.map(|c| mix(c, pal.signal, k));
                        }
                    }
                    r.text(RAIL, &l, fade, pal);
                }
            }
            r.dots(&d, y, pal, false);
            r.line(lead)
        })
        .collect()
}

/// The field, on its way into the chart: a front crosses it, and each dot falls to its bar or fades.
fn land(d: &mut Dots, bars: &[usize; CHART], since: f32, at: f32) {
    let n = d.cells * 2 - 1;
    let was = field(d.cells, at, 1.0, None);
    for (b, &high) in bars.iter().enumerate() {
        let mut from: Vec<(usize, usize, bool, f32)> = Vec::new();
        for x in b * (n + 1) / CHART..(b + 1) * (n + 1) / CHART {
            for y in 0..HIGH {
                let (ink, warm) = was.at[y * d.cells * 2 + x];
                from.push((x, y, ink > 0.0, warm));
            }
        }
        from.sort_by_key(|&(x, y, on, _)| (!on, HIGH - y, x));
        // A field narrower than its chart has too few dots here: the bar grows from its foot.
        while from.len() < high {
            from.push((b * n / CHART, HIGH - 1, false, 0.0));
        }
        for (i, (x, y, on, warm)) in from.into_iter().enumerate() {
            let u = ease((since - x as f32 / n as f32 * 0.36 - (HIGH - y) as f32 * 0.004) / 0.4);
            let keep = i < high;
            let ink = match (keep, on) {
                (true, true) => 1.0,
                (true, false) => u,
                (false, true) => 1.0 - smooth(u * 1.5),
                (false, false) => continue,
            };
            let to = (HIGH - 1 - i % high) as f32;
            d.put(x as f32 + (b as f32 - x as f32) * u, y as f32 + (to - y as f32) * u, ink, warm * (1.0 - u));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "Read the question\nParis to Vienna, two people, any night\n\nCompared three routes\nNightjet, TGV and Railjet, and a morning flight from Orly\n\nWeighed the cost\nA couchette against flights plus an extra hotel night";

    fn rows(l: &[Line]) -> Vec<String> {
        l.iter().map(|l| l.to_string()).collect()
    }

    fn count(l: &[Line]) -> u32 {
        l.iter().flat_map(|l| l.to_string().chars().collect::<Vec<_>>()).filter(|c| ('\u{2800}'..='\u{28FF}').contains(c)).map(|c| (c as u32 - 0x2800).count_ones()).sum()
    }

    fn at(p: f32) -> Look {
        Look { p: Some(p), ms: 14_000, ..Default::default() }
    }

    #[test]
    fn every_width_and_moment_fits() {
        let pal = Pal::night();
        for text in ["", "ok", TEXT, "思考しています。次の手順を確認する\n\n二つ目 🦀 の段落", &"word ".repeat(900)] {
            for w in [1, 5, 12, 26, 28, 29, 40, 80, 107] {
                for lead in ["", "  "] {
                    for look in [Look::default(), at(0.01), at(0.3), at(0.6), at(0.99), Look { land: Some((0.0, 3.0)), ..Default::default() }, Look { land: Some((0.5, 3.0)), ..Default::default() }] {
                        for open in [false, true] {
                            for l in render(text, open, &look, w, lead, &pal) {
                                if w > 20 {
                                    assert!(l.width() <= w, "{w} {look:?}: {l}");
                                }
                            }
                        }
                    }
                }
                live(text, w, &pal, 1.0, 0.5, Some(0.2), |s, _| s.trim().chars().rev().take(3).collect());
            }
        }
    }

    #[test]
    fn it_opens_and_shuts_without_a_jump() {
        let pal = Pal::night();
        let (shut, open) = (render(TEXT, false, &Look { ms: 14_000, ..Default::default() }, 80, "", &pal), render(TEXT, true, &Look { ms: 14_000, ..Default::default() }, 80, "", &pal));
        assert!(rows(&shut)[0].contains("Thought for 14s ▸"));
        assert!(rows(&open)[0].starts_with("Thought for 14s ▾"));
        // The first and last frames of the motion are the pictures it moves between.
        assert_eq!(count(&render(TEXT, true, &at(0.0001), 80, "", &pal)), count(&shut));
        assert_eq!(rows(&render(TEXT, true, &at(1.0), 80, "", &pal)), rows(&open));
        let mut was = shut.len();
        for i in 1..=60 {
            let now = render(TEXT, true, &at(i as f32 / 60.0), 80, "", &pal).len();
            assert!(now >= was && now - was <= 1, "{was} -> {now} at {i}");
            was = now;
        }
        assert_eq!(was, open.len());
    }

    #[test]
    fn a_short_thought_keeps_all_its_bars_when_it_opens() {
        let pal = Pal::night();
        let shut = count(&render("Just this.", false, &Look::default(), 80, "", &pal));
        assert_eq!(count(&render("Just this.", true, &at(0.0001), 80, "", &pal)), shut);
    }

    #[test]
    fn the_field_lands_from_the_dots_on_screen() {
        let pal = Pal::night();
        let live = live(TEXT, 80, &pal, 5.0, 1.0, None, |_, _| String::new());
        let first = render(TEXT, false, &Look { land: Some((0.0, 5.0)), ..Default::default() }, 80, "", &pal);
        let dots = |l: &Line| l.to_string().chars().take(60).filter(|c| ('\u{2800}'..='\u{28FF}').contains(c)).collect::<String>();
        assert_eq!(dots(&live[0]), dots(&first[0]));
        assert_eq!(dots(&live[1]), dots(&first[1]));
        let done = render(TEXT, false, &Look { land: Some((LAND_S, 5.0)), ..Default::default() }, 80, "", &pal);
        assert_eq!(rows(&done), rows(&render(TEXT, false, &Look::default(), 80, "", &pal)));
    }

    #[test]
    fn nothing_a_long_thought_says_is_dropped() {
        let pal = Pal::night();
        let text = (0..20).map(|i| format!("Step number {i}\nwith its detail {i}")).collect::<Vec<_>>().join("\n\n");
        let open = rows(&render(&text, true, &Look::default(), 80, "", &pal)).join("\n");
        assert!((0..20).all(|i| open.contains(&format!("Step number {i}")) && open.contains(&format!("detail {i}"))));
    }

    #[test]
    fn everything_is_said_once() {
        let bare = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        for text in [
            "Step 300 now beats stage 1 on GSM8K (14.1%) and keeps recall strong, so it's the first checkpoint better than stage 1 on both. About 300 steps (~2.2 h) remain.",
            "The score is 14.1% now. It was 9.3% before. Version 0.1.13 fixed it.",
            "Look at src/ui.rs and web/app.js first. Then run the tests.",
            TEXT,
        ] {
            let said = steps(text).into_iter().map(|(t, d)| format!("{t} {d}")).collect::<String>();
            assert_eq!(bare(&said), bare(text));
            let open = render(text, true, &Look::default(), 200, "", &Pal::night());
            assert_eq!(bare(&rows(&open)[1..].join(" ")), bare(text));
        }
    }

    #[test]
    fn the_step_under_the_pointer_warms_with_its_bars() {
        let pal = Pal::night();
        let lines = render(TEXT, true, &Look { warm: vec![(1, 1.0)], ..Default::default() }, 80, "", &pal);
        for (y, l) in lines.iter().enumerate().skip(1) {
            let warm = l.spans.iter().any(|s| s.style.fg == Some(pal.signal));
            assert_eq!(warm, step_of_row(TEXT, 80, 0, &pal, y) == Some(1), "{y}: {l}");
        }
    }
}
