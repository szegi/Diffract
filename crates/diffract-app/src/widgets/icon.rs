//! Small line icons, drawn on a 20 × 20 grid.

use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

use crate::theme::Palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Filter,
    Options,
    Swap,
    Sample,
    Clear,
    Export,
    Theme,
    Open,
    Closed,
}

pub const ICON_SIZE: f32 = 17.0;

type Line = &'static [(f32, f32)];

impl Icon {
    fn lines(self) -> &'static [Line] {
        match self {
            Icon::Filter => &[&[
                (3.0, 5.0),
                (17.0, 5.0),
                (11.5, 11.5),
                (11.5, 16.0),
                (8.5, 17.5),
                (8.5, 11.5),
                (3.0, 5.0),
            ]],
            Icon::Options => &[
                &[(3.0, 6.0), (11.0, 6.0)],
                &[(15.0, 6.0), (17.0, 6.0)],
                &[(3.0, 14.0), (5.0, 14.0)],
                &[(9.0, 14.0), (17.0, 14.0)],
            ],
            Icon::Swap => &[
                &[(4.0, 7.0), (15.0, 7.0), (12.0, 4.0)],
                &[(16.0, 13.0), (5.0, 13.0), (8.0, 16.0)],
            ],
            Icon::Sample => &[
                &[
                    (6.0, 3.0),
                    (12.0, 3.0),
                    (16.0, 7.0),
                    (16.0, 17.0),
                    (6.0, 17.0),
                    (6.0, 3.0),
                ],
                &[(12.0, 3.0), (12.0, 7.0), (16.0, 7.0)],
            ],
            Icon::Clear => &[
                &[(5.0, 6.0), (15.0, 6.0)],
                &[(8.0, 6.0), (8.0, 4.0), (12.0, 4.0), (12.0, 6.0)],
                &[(6.5, 6.0), (7.3, 16.0), (12.7, 16.0), (13.5, 6.0)],
            ],
            Icon::Export => &[
                &[(10.0, 3.0), (10.0, 12.0)],
                &[(6.5, 8.5), (10.0, 12.0), (13.5, 8.5)],
                &[(4.0, 14.0), (4.0, 17.0), (16.0, 17.0), (16.0, 14.0)],
            ],
            Icon::Theme => &[],
            Icon::Open => &[&[(6.0, 8.0), (10.0, 12.0), (14.0, 8.0)]],
            Icon::Closed => &[&[(8.0, 6.0), (12.0, 10.0), (8.0, 14.0)]],
        }
    }

    /// Centres and radii.
    fn circles(self) -> &'static [((f32, f32), f32)] {
        match self {
            Icon::Options => &[((13.0, 6.0), 2.0), ((7.0, 14.0), 2.0)],
            Icon::Theme => &[((10.0, 10.0), 5.0)],
            _ => &[],
        }
    }

    pub fn paint(self, painter: &Painter, center: Pos2, color: Color32) {
        let scale = ICON_SIZE / 20.0;
        let at = |(x, y): (f32, f32)| center + vec2(x - 10.0, y - 10.0) * scale;
        let stroke = Stroke::new(1.4, color);
        for line in self.lines() {
            painter.line(line.iter().map(|point| at(*point)).collect(), stroke);
        }
        for (middle, radius) in self.circles() {
            painter.circle_stroke(at(*middle), radius * scale, stroke);
        }
        if self == Icon::Theme {
            let steps = 0..=12;
            let angle = |i: i32| (i as f32 / 12.0 - 0.5) * std::f32::consts::PI;
            let half =
                steps.map(|i| at((10.0 + 5.0 * angle(i).cos(), 10.0 + 5.0 * angle(i).sin())));
            painter.add(Shape::convex_polygon(half.collect(), color, Stroke::NONE));
        }
    }
}

/// The app's mark: two sheets and what they share.
pub fn paint_logo(painter: &Painter, center: Pos2, palette: &Palette) {
    let sheet = |x: f32, y: f32| Rect::from_min_size(center + vec2(x, y), vec2(10.0, 14.0));
    let (left, right) = (palette.accent, palette.modified);
    let edge = |color| Stroke::new(1.6, color);
    painter.rect_stroke(sheet(-9.0, -8.0), 2.5, edge(left), StrokeKind::Middle);
    painter.rect(
        sheet(-1.0, -6.5),
        2.5,
        right.gamma_multiply(0.18),
        edge(right),
        StrokeKind::Middle,
    );
    for y in [-3.0, 0.5, 4.0] {
        let from = center + vec2(-1.5, y);
        let stroke = Stroke::new(1.4, palette.text);
        painter.line_segment([from, from + vec2(3.0, 0.0)], stroke);
    }
}
