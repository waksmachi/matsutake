//! Strokes of a character: the path data of KanjiVG.
//!
//! A path is a start point and 1 or more cubic Bézier curves, in the 109 × 109 box of KanjiVG. As
//! numbers, it is the start point (x, y), then 6 numbers for each curve: the 2 control points and
//! the end point. `content.db` holds it as SVG path data with only `M` and `C`, in absolute
//! coordinates, as [`format_path`] writes it.

/// The side of the square box of KanjiVG, in which the coordinates of a path lie.
pub const BOX: f64 = 109.0;

/// Path data that [`parse_path`] does not read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct PathError(String);

fn error(message: impl Into<String>) -> PathError {
    PathError(message.into())
}

/// Reads the SVG path data of a KanjiVG stroke, and gives it in absolute coordinates as the start
/// point, then 6 numbers for each curve. The data has 1 `M` or `m` at its start, then `C`, `c`,
/// `S`, or `s` commands; `S` and `s` become curves whose first control point is the reflection of
/// the last control point of the curve before.
pub fn parse_path(data: &str) -> Result<Vec<f64>, PathError> {
    let mut tokens = Tokens {
        data: data.as_bytes(),
        at: 0,
    };
    let mut points: Vec<f64> = Vec::new();
    let mut command: Option<u8> = None;
    // The current point, and the second control point of the last curve.
    let mut current = (0.0, 0.0);
    let mut control: Option<(f64, f64)> = None;
    while !tokens.at_end() {
        let c = match tokens.command() {
            Some(c) => {
                if !matches!(c, b'M' | b'm' | b'C' | b'c' | b'S' | b's') {
                    return Err(error(format!("command {:?} in {data:?}", char::from(c))));
                }
                command = Some(c);
                if !matches!(c, b'M' | b'm') {
                    continue;
                }
                c
            }
            // More numbers repeat the command. After the point of `M`, they would be an implicit
            // line.
            None => match command {
                Some(c) if !matches!(c, b'M' | b'm') => c,
                _ => return Err(error(format!("number without a command in {data:?}"))),
            },
        };
        let relative = c.is_ascii_lowercase();
        let origin = if relative { current } else { (0.0, 0.0) };
        let mut point = || -> Result<(f64, f64), PathError> {
            Ok((
                origin.0 + tokens.number(data)?,
                origin.1 + tokens.number(data)?,
            ))
        };
        match c.to_ascii_uppercase() {
            b'M' => {
                if !points.is_empty() {
                    return Err(error(format!("second move in {data:?}")));
                }
                current = point()?;
                points.extend([current.0, current.1]);
                // The next token must be a command.
                command = None;
            }
            b'C' | b'S' => {
                if points.is_empty() {
                    return Err(error(format!("curve before the move in {data:?}")));
                }
                let first = if c.eq_ignore_ascii_case(&b'C') {
                    point()?
                } else {
                    let (x, y) = control.unwrap_or(current);
                    (2.0 * current.0 - x, 2.0 * current.1 - y)
                };
                let second = point()?;
                let end = point()?;
                points.extend([first.0, first.1, second.0, second.1, end.0, end.1]);
                current = end;
                control = Some(second);
            }
            _ => unreachable!("the commands are checked"),
        }
    }
    if points.len() < 8 {
        return Err(error(format!("path with no curve: {data:?}")));
    }
    Ok(points)
}

/// Writes a path of [`parse_path`] as SVG path data: `M`, then a `C` for each curve, with each
/// number rounded to 2 decimals.
pub fn format_path(points: &[f64]) -> String {
    let mut data = String::new();
    for (i, pair) in points.chunks(2).enumerate() {
        let separator = match i {
            0 => "M",
            i if i % 3 == 1 => " C",
            _ => " ",
        };
        data.push_str(separator);
        data.push_str(&format_number(pair[0]));
        data.push(',');
        data.push_str(&format_number(pair.get(1).copied().unwrap_or(0.0)));
    }
    data
}

/// A number rounded to 2 decimals, with no trailing zeros: 15.25, 34, -0.5.
fn format_number(n: f64) -> String {
    let text = format!("{:.2}", n);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    match text {
        "-0" => "0".to_owned(),
        _ => text.to_owned(),
    }
}

/// The commands and numbers of SVG path data. Spaces and commas separate them, and a sign, or a
/// second `.`, starts a new number: `0.5-1.5.5` is 0.5, -1.5, 0.5.
struct Tokens<'a> {
    data: &'a [u8],
    at: usize,
}

impl Tokens<'_> {
    fn skip_separators(&mut self) {
        while self
            .data
            .get(self.at)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == b',')
        {
            self.at += 1;
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip_separators();
        self.at == self.data.len()
    }

    /// The next token if it is a command, or `None` if it is a number.
    fn command(&mut self) -> Option<u8> {
        self.skip_separators();
        let b = *self.data.get(self.at)?;
        let is_command = b.is_ascii_alphabetic() && !matches!(b, b'e' | b'E');
        is_command.then(|| {
            self.at += 1;
            b
        })
    }

    /// The next token, which a command needs to be a number.
    fn number(&mut self, data: &str) -> Result<f64, PathError> {
        let missing = || error(format!("missing number in {data:?}"));
        if self.at_end() || self.data[self.at].is_ascii_alphabetic() {
            return Err(missing());
        }
        let start = self.at;
        let digits = |tokens: &mut Self| {
            let from = tokens.at;
            while tokens.data.get(tokens.at).is_some_and(u8::is_ascii_digit) {
                tokens.at += 1;
            }
            tokens.at - from
        };
        if matches!(self.data.get(self.at), Some(b'+' | b'-')) {
            self.at += 1;
        }
        let mut count = digits(self);
        if self.data.get(self.at) == Some(&b'.') {
            self.at += 1;
            count += digits(self);
        }
        if count == 0 {
            return Err(missing());
        }
        if matches!(self.data.get(self.at), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.data.get(self.at), Some(b'+' | b'-')) {
                self.at += 1;
            }
            digits(self);
        }
        let text = std::str::from_utf8(&self.data[start..self.at]).expect("ASCII");
        text.parse()
            .map_err(|_| error(format!("bad number {text:?} in {data:?}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(data: &str) -> Vec<f64> {
        parse_path(data).unwrap()
    }

    #[test]
    fn absolute_curve() {
        assert_eq!(
            parse("M26,15.25C28.82,16.66,33.29,21.05,34,23.25"),
            [26.0, 15.25, 28.82, 16.66, 33.29, 21.05, 34.0, 23.25]
        );
    }

    #[test]
    fn relative_curves_add_up() {
        let points = parse("M26,15.25c2.82,1.41,7.29,5.8,8,8c1,1,2,2,3,3");
        assert_eq!(
            format_path(&points),
            "M26,15.25 C28.82,16.66 33.29,21.05 34,23.25 C35,24.25 36,25.25 37,26.25"
        );
    }

    #[test]
    fn numbers_without_separators() {
        // A sign starts a number, and so does a second `.`.
        let points = parse("M12.37,32.97c7.02-0.59,17.78-1.75.5.5");
        assert_eq!(
            format_path(&points),
            "M12.37,32.97 C19.39,32.38 30.15,31.22 12.87,33.47"
        );
    }

    #[test]
    fn relative_move_starts_at_the_origin() {
        assert_eq!(parse("m1,2c0,0,0,0,1,1")[..2], [1.0, 2.0]);
    }

    #[test]
    fn smooth_curve_reflects_the_last_control_point() {
        let points = parse("M0,0C0,10,10,10,10,0S20,-10,20,0");
        // The first control point of the second curve is (10, 0) reflected from (10, 10).
        assert_eq!(points[8..], [10.0, -10.0, 20.0, -10.0, 20.0, 0.0]);
        let relative = parse("M0,0C0,10,10,10,10,0s10,-10,10,0");
        assert_eq!(relative, points);
    }

    #[test]
    fn smooth_curve_first_uses_the_current_point() {
        let points = parse("M5,5S10,10,20,20");
        assert_eq!(points[2..4], [5.0, 5.0]);
    }

    #[test]
    fn commands_repeat() {
        let points = parse("M0,0c1,1,2,2,3,3,1,1,2,2,3,3");
        assert_eq!(points.len(), 14);
        assert_eq!(points[12..], [6.0, 6.0]);
    }

    #[test]
    fn rejects_other_paths() {
        for data in [
            "",
            "M0,0",
            "C0,0,1,1,2,2",
            "M0,0L5,5",
            "M0,0 5,5",
            "M0,0c1,1,2,2,3",
            "M0,0c1,1,2,2,3,3M0,0c1,1,2,2,3,3",
            "M0,0c1,1,2,2,3,3z",
        ] {
            assert!(parse_path(data).is_err(), "{data}");
        }
    }

    #[test]
    fn format_rounds_to_2_decimals() {
        assert_eq!(
            format_path(&[0.1 + 0.2, -0.001, 1.0, 2.5, 3.456, 4.0, 5.0, 6.0]),
            "M0.3,0 C1,2.5 3.46,4 5,6"
        );
    }

    #[test]
    fn formatted_path_parses_to_the_same_points() {
        let data = format_path(&parse(
            "M51.79,17.49c1.38,0.26,3.91,0.28,5.27,0.15C63.88,17,72.62,15.62,80,15.32c2.3-0.1,3.67,0.04,4.81,0.15",
        ));
        assert_eq!(format_path(&parse(&data)), data);
    }
}
