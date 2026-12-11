use rune::{Color, El, Shape, TextStyle, canvas_with, el, row, text};

use super::error::Tone;
use super::state;
use crate::tokens::{Tokens, package};

pub const PINS: usize = 3;
pub const ENGRAVED_FROM: f32 = 56.0;
pub const FOOTPRINT: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub body: [f32; 4],
    pub radius: f32,
    pub die: [f32; 4],
    pub pins: [[f32; 4]; 2 * PINS],
    pub dot: [f32; 3],
}

pub fn body(size: f32) -> Body {
    let reach = (size * 0.13).round().max(2.0);
    let y = (size * 0.07).round().max(1.0);
    let (x, w, h) = (reach, size - 2.0 * reach, size - 2.0 * y);
    let radius = (size * 0.14).max(2.0);
    let pin_h = (size * 0.085).max(1.5);
    let span = h - 2.0 * radius;
    let tuck = (size * 0.05).max(1.0);
    let mut pins = [[0.0; 4]; 2 * PINS];
    for i in 0..PINS {
        let top = y + radius + span * (i as f32 + 0.5) / PINS as f32 - pin_h / 2.0;
        pins[i] = [0.0, top, reach + tuck, pin_h];
        pins[PINS + i] = [size - reach - tuck, top, reach + tuck, pin_h];
    }
    let side = w.min(h) * 0.6;
    let die = [x + (w - side) / 2.0, y + (h - side) / 2.0, side, side];
    let r = (size * 0.035).max(1.0);
    Body {
        body: [x, y, w, h],
        radius,
        die,
        pins,
        dot: [x + radius * 0.75, y + radius * 0.75, r],
    }
}

fn letter_style(size: f32) -> TextStyle {
    TextStyle::new((size * 0.34).round().clamp(10.0, 30.0), 600.0).mono()
}

pub fn die(t: &Tokens, key: &str, letter: char, ring: Option<Tone>, size: f32) -> El {
    let b = body(size);
    let p = package(t.dark);
    let (pin, shade, engrave) = (p.pin, p.pin_shade, p.engrave);
    let pins = canvas_with(move |_, _| draw_pins(&b, pin, shade))
        .absolute(0.0, 0.0)
        .size(size, size)
        .a11y_hidden();
    let [x, y, w, h] = b.body;
    let [dx, dy, dw, dh] = b.die;
    let [cx, cy, r] = b.dot;
    let engraved = size >= ENGRAVED_FROM;
    let mut package_body = el()
        .absolute(x, y)
        .size(w, h)
        .radius(b.radius)
        .continuous_corners()
        .fill(p.bottom)
        .linear_gradient(std::f32::consts::PI, [(0.0, p.top), (1.0, p.bottom)])
        .shadow(0.5, 1.5, t.contact)
        .a11y_hidden();
    package_body = match ring {
        Some(tone) => package_body.border(1.5, state::tone_color(t, tone)),
        None => package_body.border(1.0, p.rim),
    };
    let mut out = row()
        .key(format!("mark/{key}"))
        .size(size, size)
        .center()
        .a11y_hidden()
        .child(pins)
        .child(package_body)
        .child(
            el().absolute(dx, dy)
                .size(dw, dh)
                .radius(b.radius * 0.6)
                .continuous_corners()
                .border(1.0, engrave)
                .a11y_hidden(),
        )
        .child(
            el().absolute(cx - r, cy - r)
                .size(2.0 * r, 2.0 * r)
                .radius(r)
                .fill(engrave)
                .a11y_hidden(),
        )
        .child(
            text(letter.to_string())
                .font(letter_style(size))
                .color(p.ink),
        );
    if engraved {
        out = out.pb(dh * 0.16);
        for (i, share) in [0.5_f32, 0.32].into_iter().enumerate() {
            let line = (dw * share).round();
            out = out.child(
                el().absolute(dx + (dw - line) / 2.0, dy + dh * (0.74 + 0.1 * i as f32))
                    .size(line, 1.5)
                    .radius(0.75)
                    .fill(engrave)
                    .a11y_hidden(),
            );
        }
    }
    out
}

pub fn seated(t: &Tokens, key: &str, letter: char, ring: Option<Tone>, size: f32) -> El {
    let b = body(size);
    let (well, pad) = (t.edge, t.edge_strong);
    let footprint = canvas_with(move |_, _| draw_footprint(&b, well, pad))
        .absolute(0.0, 0.0)
        .size(size, size)
        .a11y_hidden();
    row()
        .key(format!("seat/{key}"))
        .size(size, size)
        .a11y_hidden()
        .child(footprint)
        .child(die(t, key, letter, ring, size))
}

fn draw_footprint(b: &Body, well: Color, pad: Color) -> Shape {
    let [x, y, w, h] = b.body;
    let f = FOOTPRINT;
    let mut s =
        Shape::new().rounded_rect([x - f, y - f, w + 2.0 * f, h + 2.0 * f], b.radius + f, well);
    for p in b.pins {
        let outer = if p[0] == 0.0 { p[0] } else { p[0] + p[2] * 0.4 };
        s = s.rounded_rect(
            [outer - 1.0, p[1] - 1.0, p[2] * 0.6 + 1.0, p[3] + 2.0],
            1.0,
            pad,
        );
    }
    s
}

fn draw_pins(b: &Body, pin: Color, shade: Color) -> Shape {
    b.pins.iter().fold(Shape::new(), |s, p| {
        let half = p[3] / 2.0;
        s.rounded_rect(*p, p[3] / 3.0, shade).rounded_rect(
            [p[0], p[1], p[2], half + 0.5],
            p[3] / 3.0,
            pin,
        )
    })
}

pub fn socket(t: &Tokens, size: f32) -> El {
    let b = body(size);
    let (line, hole) = (t.edge_strong, t.edge);
    canvas_with(move |_, _| {
        let [x, y, w, h] = b.body;
        let mut s = Shape::new();
        for p in b.pins {
            s = s.rounded_rect(p, p[3] / 3.0, hole);
        }
        let dash = 3.0;
        let r = b.radius;
        let mut edge = Vec::new();
        let mut at = x + r;
        while at < x + w - r {
            edge.push(([at, y], [(at + dash).min(x + w - r), y]));
            edge.push(([at, y + h], [(at + dash).min(x + w - r), y + h]));
            at += 2.0 * dash;
        }
        let mut at = y + r;
        while at < y + h - r {
            edge.push(([x, at], [x, (at + dash).min(y + h - r)]));
            edge.push(([x + w, at], [x + w, (at + dash).min(y + h - r)]));
            at += 2.0 * dash;
        }
        for (a, z) in edge {
            s = s.line(a, z, 1.0, rune::LineCap::Round, line);
        }
        s
    })
    .size(size, size)
    .a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chip_has_three_pins_a_side_tucked_under_its_body() {
        for size in [28.0, 40.0, 88.0] {
            let b = body(size);
            let [x, y, w, h] = b.body;
            assert!(x > 0.0 && x + w < size);
            assert!(y > 0.0 && y + h < size);
            for p in b.pins {
                assert!(p[0] >= 0.0 && p[0] + p[2] <= size + 0.01);
                assert!(p[1] > y && p[1] + p[3] < y + h);
            }
            assert!(
                b.pins[..PINS]
                    .iter()
                    .all(|p| p[0] == 0.0 && p[0] + p[2] > x)
            );
            assert!(b.pins[PINS..].iter().all(|p| p[0] < x + w));
        }
    }

    #[test]
    fn the_die_and_pin_one_dot_sit_on_the_body() {
        let b = body(40.0);
        let [x, y, w, h] = b.body;
        let [dx, dy, dw, dh] = b.die;
        assert!(dx > x && dx + dw < x + w && dy > y && dy + dh < y + h);
        let [cx, cy, r] = b.dot;
        assert!(cx - r > x && cx + r < dx && cy - r > y && cy + r < dy);
    }

    #[test]
    fn the_footprint_and_marks_stay_inside_the_chip_s_box() {
        for size in [ENGRAVED_FROM, 64.0, 88.0] {
            let b = body(size);
            let [x, y, w, h] = b.body;
            assert!(x - FOOTPRINT >= 0.0 && x + w + FOOTPRINT <= size);
            assert!(y - FOOTPRINT >= 0.0 && y + h + FOOTPRINT <= size);
            let [_, dy, _, dh] = b.die;
            assert!(dy + dh * 0.84 + 1.5 < dy + dh);
        }
    }

    #[test]
    fn the_package_is_dark_with_light_ink_in_both_appearances() {
        for dark in [false, true] {
            let p = package(dark);
            assert!(p.top.r < 0.3 && p.bottom.r < 0.2);
            assert!(p.ink.r > 0.85);
        }
    }
}
