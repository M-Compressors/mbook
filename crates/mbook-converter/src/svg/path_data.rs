//! The path data of a vector picture, written again with relative
//! coordinates.
//!
//! `usvg` writes every point of a path as absolute coordinates, with up to
//! eight decimals and the noise of its `f32` arithmetic (`985.80994`), so a
//! drawing it writes back is about half as large again as its source, even
//! compressed. Here each point is written relative to the point before it,
//! rounded to a step that suits the coordinates of its path, in the shortest
//! notation that SVG allows.
//!
//! Each point is rounded where it is, and its offset is taken from the
//! rounded point before it, so that rounding errors do not add up along a
//! path: every point lies within half a step of where `usvg` put it.

use std::fmt::Write as _;
use svgtypes::{SimplePathSegment, SimplifyingPathParser};

/// The step of rounding of a path is the largest power of ten that is at
/// most this part of the largest coordinate of the path. A point then moves
/// by at most a 400,000th of it: far less than a pixel at any size a
/// picture is shown at, and well above the noise of `f32`, which is about a
/// 8,000,000th.
const PARTS: f64 = 200_000.0;

/// The most decimals a coordinate is written with: as many as `usvg`
/// writes.
const MAX_DECIMALS: u8 = 8;

/// The opening of a `d` attribute in what `usvg` writes.
const ATTRIBUTE: &str = " d=\"";

/// A document that `usvg` wrote, with the data of every path written again
/// with relative coordinates. `usvg` puts every attribute value in double
/// quotes, writes a quote inside one as `&quot;`, and gives an attribute `d`
/// to paths only; path data that cannot be read is left as it is.
pub(super) fn compact(svg: &str) -> String {
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some((before, after)) = rest.split_once(ATTRIBUTE) {
        let Some((data, after)) = after.split_once('"') else {
            break;
        };
        out.push_str(before);
        out.push_str(ATTRIBUTE);
        out.push_str(relative(data).as_deref().unwrap_or(data));
        out.push('"');
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Path data written with relative coordinates; `None` when it cannot be
/// read or has a coordinate that is not finite.
fn relative(data: &str) -> Option<String> {
    let segments = SimplifyingPathParser::from(data)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let largest = segments
        .iter()
        .flat_map(|segment| numbers(*segment))
        .try_fold(0.0_f64, |largest, number| {
            number.is_finite().then(|| largest.max(number.abs()))
        })?;
    let decimals = (0..MAX_DECIMALS)
        .find(|&decimals| 10_f64.powi(-i32::from(decimals)) <= largest / PARTS)
        .unwrap_or(MAX_DECIMALS);
    let mut writer = Writer::new(decimals, data.len());
    for segment in segments {
        writer.segment(segment);
    }
    Some(writer.out)
}

/// The coordinates of a segment, its point and its control points, and
/// zeros for the rest.
fn numbers(segment: SimplePathSegment) -> [f64; 6] {
    match segment {
        SimplePathSegment::MoveTo { x, y } | SimplePathSegment::LineTo { x, y } => {
            [x, y, 0.0, 0.0, 0.0, 0.0]
        }
        SimplePathSegment::Quadratic { x1, y1, x, y } => [x1, y1, x, y, 0.0, 0.0],
        SimplePathSegment::CurveTo {
            x1,
            y1,
            x2,
            y2,
            x,
            y,
        } => [x1, y1, x2, y2, x, y],
        SimplePathSegment::ClosePath => [0.0; 6],
    }
}

/// A point counted in steps of rounding: whole numbers.
type Point = (f64, f64);

/// Writes segments of absolute coordinates as relative path data.
struct Writer {
    out: String,
    decimals: usize,
    /// Steps of rounding to one unit.
    scale: f64,
    /// The current point, rounded.
    current: Point,
    /// The first point of the current subpath, rounded.
    start: Point,
    /// The command that more numbers continue without its letter.
    implicit: Option<char>,
    /// Whether the last thing written is a number, and whether it has a
    /// decimal point.
    number: Option<bool>,
    buffer: String,
}

impl Writer {
    fn new(decimals: u8, capacity: usize) -> Self {
        Self {
            out: String::with_capacity(capacity),
            decimals: usize::from(decimals),
            scale: 10_f64.powi(i32::from(decimals)),
            current: (0.0, 0.0),
            start: (0.0, 0.0),
            implicit: None,
            number: None,
            buffer: String::new(),
        }
    }

    /// Writes a segment. A line along an axis is written as `h` or `v`.
    fn segment(&mut self, segment: SimplePathSegment) {
        match segment {
            SimplePathSegment::MoveTo { x, y } => {
                self.command('m');
                self.current = self.offset(x, y);
                self.start = self.current;
                self.implicit = Some('l');
            }
            SimplePathSegment::LineTo { x, y } => {
                let to = self.round(x, y);
                let (dx, dy) = (to.0 - self.current.0, to.1 - self.current.1);
                if dy == 0.0 {
                    self.command('h');
                    self.number(dx);
                } else if dx == 0.0 {
                    self.command('v');
                    self.number(dy);
                } else {
                    self.command('l');
                    self.number(dx);
                    self.number(dy);
                }
                self.current = to;
            }
            SimplePathSegment::Quadratic { x1, y1, x, y } => {
                self.command('q');
                self.offset(x1, y1);
                self.current = self.offset(x, y);
            }
            SimplePathSegment::CurveTo {
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                self.command('c');
                self.offset(x1, y1);
                self.offset(x2, y2);
                self.current = self.offset(x, y);
            }
            SimplePathSegment::ClosePath => {
                self.command('z');
                self.current = self.start;
                self.implicit = None;
            }
        }
    }

    /// A point in steps of rounding.
    fn round(&self, x: f64, y: f64) -> Point {
        ((x * self.scale).round(), (y * self.scale).round())
    }

    /// Writes a point relative to the current point, and returns it
    /// rounded.
    fn offset(&mut self, x: f64, y: f64) -> Point {
        let point = self.round(x, y);
        self.number(point.0 - self.current.0);
        self.number(point.1 - self.current.1);
        point
    }

    /// Writes the letter of a command, unless the numbers that follow
    /// continue the command before it.
    fn command(&mut self, letter: char) {
        if self.implicit != Some(letter) {
            self.out.push(letter);
            self.number = None;
        }
        self.implicit = Some(letter);
    }

    /// Writes a number of steps in the fewest characters: without trailing
    /// zeros, without a zero before the decimal point, and without a space
    /// where a minus sign or a second decimal point already separates it
    /// from the number before.
    fn number(&mut self, steps: f64) {
        self.buffer.clear();
        // Adding zero turns -0 into 0. Writing to a `String` cannot fail.
        let _ = write!(
            self.buffer,
            "{:.*}",
            self.decimals,
            steps / self.scale + 0.0
        );
        let mut text = self.buffer.as_str();
        if text.contains('.') {
            text = text.trim_end_matches('0').trim_end_matches('.');
        }
        let (sign, digits) = match text.strip_prefix('-') {
            Some(digits) => ("-", digits),
            None => ("", text),
        };
        let digits = digits
            .strip_prefix('0')
            .filter(|fraction| fraction.starts_with('.'))
            .unwrap_or(digits);
        let point = digits.starts_with('.');
        if let Some(had_point) = self.number
            && sign.is_empty()
            && !(point && had_point)
        {
            self.out.push(' ');
        }
        self.out.push_str(sign);
        self.out.push_str(digits);
        self.number = Some(digits.contains('.'));
    }
}

#[cfg(test)]
mod tests {
    use super::{compact, relative};
    use std::fmt::Write as _;
    use svgtypes::{SimplePathSegment, SimplifyingPathParser};

    fn points(data: &str) -> Vec<SimplePathSegment> {
        SimplifyingPathParser::from(data)
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn every_command_is_written_relative_to_the_point_before_it() {
        assert_eq!(
            relative("M 10 10 L 20 10 L 20 30 L 25 35 Z M 30 30 L 31 31").unwrap(),
            "m10 10h10v20l5 5zm20 20 1 1"
        );
        assert_eq!(
            relative("M 10 10 C 20 20 30 20 40 10 C 50 0 60 0 70 10 Q 80 0 90 10").unwrap(),
            "m10 10c10 10 20 10 30 0 10-10 20-10 30 0q10-10 20 0"
        );
    }

    #[test]
    fn numbers_are_written_without_what_they_do_not_need() {
        assert_eq!(
            relative("M 0.5 0.5 L 0 0 L 0.25 1.5").unwrap(),
            "m.5.5-.5-.5.25 1.5"
        );
        assert_eq!(relative("M 0 0 L 0 0").unwrap(), "m0 0h0");
    }

    #[test]
    fn coordinates_are_rounded_to_a_step_that_suits_the_path() {
        // The largest coordinate is about 1,500: three decimals, and the
        // noise of `f32` is gone.
        assert_eq!(
            relative("M 0 743.55 L 985.80994 1487.28").unwrap(),
            "m0 743.55 985.81 743.73"
        );
        assert_eq!(
            relative("M 0 0 L 0.0012345678 0.001").unwrap(),
            "m0 0 .00123457.001"
        );
        // A step of one at most, eight decimals at least.
        assert_eq!(
            relative("M 1000000.4 0 L 3.4 0").unwrap(),
            "m1000000 0h-999997"
        );
        assert_eq!(
            relative("M 0 0 L 0.000000004 0.000000006").unwrap(),
            "m0 0v.00000001"
        );
    }

    #[test]
    fn rounding_errors_do_not_add_up_along_a_path() {
        let mut data = String::from("M 0 0");
        for i in 1..2_000_u32 {
            let i = f64::from(i);
            write!(data, " L {} {}", i * 0.123_456_789, i * 0.987_654_321).unwrap();
        }
        let written = relative(&data).unwrap();
        let (source, written) = (points(&data), points(&written));
        assert_eq!(source.len(), written.len());
        let largest = 1_999.0 * 0.987_654_321;
        for (source, written) in source.iter().zip(&written) {
            let (
                SimplePathSegment::LineTo { x: a, y: b } | SimplePathSegment::MoveTo { x: a, y: b },
                SimplePathSegment::LineTo { x: c, y: d } | SimplePathSegment::MoveTo { x: c, y: d },
            ) = (source, written)
            else {
                panic!("{source:?} became {written:?}");
            };
            assert!((a - c).abs() <= largest / 400_000.0, "{a} became {c}");
            assert!((b - d).abs() <= largest / 400_000.0, "{b} became {d}");
        }
    }

    #[test]
    fn a_subpath_starts_from_the_first_point_of_the_one_it_closed() {
        let written = relative("M 5 5 L 10 5 L 10 10 Z M 6 6 L 0 0").unwrap();
        assert_eq!(written, "m5 5h5v5zm1 1-6-6");
        assert_eq!(
            points(&written).last(),
            Some(&SimplePathSegment::LineTo { x: 0.0, y: 0.0 })
        );
    }

    #[test]
    fn path_data_that_cannot_be_read_gives_nothing() {
        assert_eq!(relative("M 0 0 L x"), None);
        assert_eq!(relative("M 0 0 L 1e400 0"), None);
        assert_eq!(relative("").as_deref(), Some(""));
    }

    #[test]
    fn every_path_of_a_document_is_rewritten_and_nothing_else() {
        let svg = "<svg width=\"10\" height=\"10\"><path id=\"a\" d=\"M 1 1 L 2 1\"/>\
                   <g transform=\"matrix(1 0 0 1 0 0)\"><path fill=\"#000\" d=\"M 3 3 L 3 4\"/></g></svg>";
        assert_eq!(
            compact(svg),
            "<svg width=\"10\" height=\"10\"><path id=\"a\" d=\"m1 1h1\"/>\
             <g transform=\"matrix(1 0 0 1 0 0)\"><path fill=\"#000\" d=\"m3 3v1\"/></g></svg>"
        );
    }

    #[test]
    fn path_data_that_cannot_be_read_is_kept() {
        let svg = "<svg><path d=\"M 0 0 L x\"/><path d=\"M 0 0 L 2 2\"/></svg>";
        assert_eq!(
            compact(svg),
            "<svg><path d=\"M 0 0 L x\"/><path d=\"m0 0 2 2\"/></svg>"
        );
        let unclosed = "<svg><path d=\"M 0 0 L 1 1";
        assert_eq!(compact(unclosed), unclosed);
    }
}
