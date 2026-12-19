//! CSS tokenization and value parsing shared by the compiler.
//!
//! The compiler keeps the CSS syntax tree deliberately small: a token tree with
//! nested function/block tokens is enough for selectors, declarations, media
//! queries, and container queries.

use cssparser::{Parser, Token};

use crate::model::{
    AspectRatio, Color, Dimension, Edges, Fixed256, FontFamily, GenericFontFamily, Length,
    Position2D,
};

/// A token in the compiler's CSS token tree.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Tok {
    Ident(String),
    AtKeyword(String),
    Hash(String),
    Str(String),
    Url(String),
    Number(f32),
    Percentage(f32),
    Dimension(f32, String),
    Delim(char),
    Comma,
    Colon,
    Semicolon,
    Whitespace,
    Comment,
    Function(String, Vec<Tok>),
    Paren(Vec<Tok>),
    Square(Vec<Tok>),
    Curly(Vec<Tok>),
    IncludeMatch,
    DashMatch,
    PrefixMatch,
    SuffixMatch,
    SubstringMatch,
    Other,
}

impl Tok {
    pub(crate) fn is_trivia(&self) -> bool {
        matches!(self, Tok::Whitespace | Tok::Comment)
    }

    pub(crate) fn ident(&self) -> Option<&str> {
        match self {
            Tok::Ident(value) => Some(value),
            _ => None,
        }
    }
}

/// Tokenizes a CSS fragment (a stylesheet, a declaration list, or a selector).
pub(crate) fn tokenize(source: &str) -> Vec<Tok> {
    let mut parser = Parser::new(source);
    tokenize_parser(&mut parser)
}

fn tokenize_parser(parser: &mut Parser<'_>) -> Vec<Tok> {
    let mut tokens = Vec::new();
    while let Ok(token) = parser.next_including_whitespace_and_comments() {
        let token = match token.clone() {
            Token::Ident(value) => Tok::Ident(value.to_string()),
            Token::AtKeyword(value) => Tok::AtKeyword(value.to_string()),
            Token::Hash(value) | Token::IDHash(value) => Tok::Hash(value.to_string()),
            Token::QuotedString(value) => Tok::Str(value.to_string()),
            Token::UnquotedUrl(value) => Tok::Url(value.to_string()),
            Token::Number { value, .. } => Tok::Number(value),
            Token::Percentage { unit_value, .. } => Tok::Percentage(unit_value * 100.0),
            Token::Dimension { value, unit, .. } => Tok::Dimension(value, unit.to_string()),
            Token::WhiteSpace(_) => Tok::Whitespace,
            Token::Comment(_) => Tok::Comment,
            Token::Colon => Tok::Colon,
            Token::Semicolon => Tok::Semicolon,
            Token::Comma => Tok::Comma,
            Token::IncludeMatch => Tok::IncludeMatch,
            Token::DashMatch => Tok::DashMatch,
            Token::PrefixMatch => Tok::PrefixMatch,
            Token::SuffixMatch => Tok::SuffixMatch,
            Token::SubstringMatch => Tok::SubstringMatch,
            Token::Delim(value) => Tok::Delim(value),
            Token::Function(name) => {
                let name = name.to_string();
                let args: Result<Vec<Tok>, cssparser::ParseError<()>> = parser
                    .parse_nested_block::<_, Vec<Tok>, ()>(|parser| Ok(tokenize_parser(parser)));
                Tok::Function(name, args.unwrap_or_default())
            }
            Token::ParenthesisBlock => {
                let args: Result<Vec<Tok>, cssparser::ParseError<()>> = parser
                    .parse_nested_block::<_, Vec<Tok>, ()>(|parser| Ok(tokenize_parser(parser)));
                Tok::Paren(args.unwrap_or_default())
            }
            Token::SquareBracketBlock => {
                let args: Result<Vec<Tok>, cssparser::ParseError<()>> = parser
                    .parse_nested_block::<_, Vec<Tok>, ()>(|parser| Ok(tokenize_parser(parser)));
                Tok::Square(args.unwrap_or_default())
            }
            Token::CurlyBracketBlock => {
                let args: Result<Vec<Tok>, cssparser::ParseError<()>> = parser
                    .parse_nested_block::<_, Vec<Tok>, ()>(|parser| Ok(tokenize_parser(parser)));
                Tok::Curly(args.unwrap_or_default())
            }
            Token::BadUrl(value) | Token::BadString(value) => Tok::Str(value.to_string()),
            Token::CDO | Token::CDC => Tok::Whitespace,
            _ => Tok::Other,
        };
        tokens.push(token);
    }
    tokens
}

/// Removes whitespace and comment tokens.
pub(crate) fn significant(tokens: &[Tok]) -> Vec<&Tok> {
    tokens.iter().filter(|token| !token.is_trivia()).collect()
}

/// Splits a token slice on top-level commas.
pub(crate) fn split_commas(tokens: &[Tok]) -> Vec<Vec<Tok>> {
    let mut parts = Vec::new();
    let mut current = Vec::new();
    for token in tokens {
        if matches!(token, Tok::Comma) {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(token.clone());
        }
    }
    if !current.is_empty() || parts.is_empty() {
        parts.push(current);
    }
    parts
}

/// Parses a CSS length, retaining relative units as constraints.
pub(crate) fn parse_length(token: &Tok) -> Option<Length> {
    match token {
        Tok::Number(value) if *value == 0.0 => Some(Length::zero()),
        Tok::Percentage(value) => Some(Length::Percent(Fixed256::from_number(*value))),
        Tok::Dimension(value, unit) => length_from_dimension(*value, unit),
        _ => None,
    }
}

fn length_from_dimension(value: f32, unit: &str) -> Option<Length> {
    let unit = unit.to_ascii_lowercase();
    let fixed = Fixed256::from_number(value);
    Some(match unit.as_str() {
        "px" => Length::Px(fixed),
        "em" => Length::Em(fixed),
        "rem" => Length::Rem(fixed),
        "ch" => Length::Ch(fixed),
        "ex" => Length::Em(Fixed256::from_number(value * 0.5)),
        "vw" => Length::Vw(fixed),
        "vh" => Length::Vh(fixed),
        "vmin" => Length::Vmin(fixed),
        "vmax" => Length::Vmax(fixed),
        // Absolute units are converted to CSS px at compile time.
        "pt" => Length::Px(Fixed256::from_number(value * 96.0 / 72.0)),
        "pc" => Length::Px(Fixed256::from_number(value * 16.0)),
        "in" => Length::Px(Fixed256::from_number(value * 96.0)),
        "cm" => Length::Px(Fixed256::from_number(value * 96.0 / 2.54)),
        "mm" => Length::Px(Fixed256::from_number(value * 96.0 / 25.4)),
        "q" => Length::Px(Fixed256::from_number(value * 96.0 / 101.6)),
        _ => return None,
    })
}

/// Parses `auto` or a length.
pub(crate) fn parse_dimension(token: &Tok) -> Option<Dimension> {
    if token.ident() == Some("auto") {
        return Some(Dimension::Auto);
    }
    parse_length(token).map(Dimension::Length)
}

/// Parses a unitless number.
pub(crate) fn parse_number(token: &Tok) -> Option<f32> {
    match token {
        Tok::Number(value) => Some(*value),
        _ => None,
    }
}

/// Parses a percentage as a CSS number (`50%` becomes `50.0`).
pub(crate) fn parse_percentage(token: &Tok) -> Option<f32> {
    match token {
        Tok::Percentage(value) => Some(*value),
        _ => None,
    }
}

/// Parses a number or percentage (used by opacity and unitless ratios).
pub(crate) fn parse_number_or_percentage(token: &Tok) -> Option<f32> {
    parse_number(token).or_else(|| parse_percentage(token).map(|value| value / 100.0))
}

/// Parses a color. `currentcolor` is reported separately so the compiler can
/// resolve it against the inherited color.
pub(crate) fn parse_color(token: &Tok) -> Option<ColorValue> {
    match token {
        Tok::Ident(name) => {
            let name = name.to_ascii_lowercase();
            if name == "currentcolor" {
                return Some(ColorValue::CurrentColor);
            }
            if name == "transparent" {
                return Some(ColorValue::Color(Color::TRANSPARENT));
            }
            cssparser::color::parse_named_color(&name)
                .ok()
                .map(|(r, g, b)| ColorValue::Color(Color::rgba(r, g, b, 255)))
        }
        Tok::Hash(value) => cssparser::color::parse_hash_color(value.as_bytes())
            .ok()
            .map(|(r, g, b, a)| {
                ColorValue::Color(Color::rgba(
                    r,
                    g,
                    b,
                    (a.clamp(0.0, 1.0) * 255.0).round() as u8,
                ))
            }),
        Tok::Function(name, args) => parse_color_function(name, args),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ColorValue {
    Color(Color),
    CurrentColor,
}

fn parse_color_function(name: &str, args: &[Tok]) -> Option<ColorValue> {
    let name = name.to_ascii_lowercase();
    let args = significant(args);
    match name.as_str() {
        "rgb" | "rgba" => {
            let (channels, alpha) = split_alpha(&args);
            let values: Vec<f32> = channels
                .iter()
                .map(|token| match token {
                    Tok::Number(value) => Some(*value),
                    Tok::Percentage(value) => Some(*value * 255.0 / 100.0),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            if values.len() != 3 {
                return None;
            }
            let alpha = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
            Some(ColorValue::Color(Color::rgba(
                values[0].clamp(0.0, 255.0).round() as u8,
                values[1].clamp(0.0, 255.0).round() as u8,
                values[2].clamp(0.0, 255.0).round() as u8,
                (alpha * 255.0).round() as u8,
            )))
        }
        "hsl" | "hsla" => {
            let (channels, alpha) = split_alpha(&args);
            if channels.len() != 3 {
                return None;
            }
            let hue = match channels[0] {
                Tok::Number(value) => *value,
                Tok::Dimension(value, unit) => match unit.to_ascii_lowercase().as_str() {
                    "deg" => *value,
                    "rad" => value.to_degrees(),
                    "turn" => value * 360.0,
                    "grad" => value * 0.9,
                    _ => return None,
                },
                _ => return None,
            };
            let saturation = match channels[1] {
                Tok::Percentage(value) => *value / 100.0,
                _ => return None,
            };
            let lightness = match channels[2] {
                Tok::Percentage(value) => *value / 100.0,
                _ => return None,
            };
            let alpha = alpha.unwrap_or(1.0).clamp(0.0, 1.0);
            let (r, g, b) = hsl_to_rgb(hue, saturation, lightness);
            Some(ColorValue::Color(Color::rgba(
                (r * 255.0).round() as u8,
                (g * 255.0).round() as u8,
                (b * 255.0).round() as u8,
                (alpha * 255.0).round() as u8,
            )))
        }
        _ => None,
    }
}

fn split_alpha<'a>(args: &[&'a Tok]) -> (Vec<&'a Tok>, Option<f32>) {
    let mut channels = Vec::new();
    let mut alpha = None;
    let mut expect_alpha = false;
    for token in args {
        match token {
            Tok::Comma | Tok::Delim('/') => {
                if matches!(token, Tok::Delim('/')) {
                    expect_alpha = true;
                }
            }
            _ => {
                if expect_alpha {
                    alpha = parse_number_or_percentage(token);
                } else if channels.len() < 3 {
                    channels.push(*token);
                } else {
                    alpha = parse_number_or_percentage(token);
                }
            }
        }
    }
    (channels, alpha)
}

fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> (f32, f32, f32) {
    let hue = hue.rem_euclid(360.0) / 360.0;
    let saturation = saturation.clamp(0.0, 1.0);
    let lightness = lightness.clamp(0.0, 1.0);
    if saturation == 0.0 {
        return (lightness, lightness, lightness);
    }
    let q = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let p = 2.0 * lightness - q;
    (
        hue_to_rgb(p, q, hue + 1.0 / 3.0),
        hue_to_rgb(p, q, hue),
        hue_to_rgb(p, q, hue - 1.0 / 3.0),
    )
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}

/// Parses a list of 1-4 edge values.
pub(crate) fn parse_edges<T: Clone>(
    tokens: &[&Tok],
    parse: impl Fn(&Tok) -> Option<T>,
) -> Option<Edges<T>> {
    let values: Vec<T> = tokens
        .iter()
        .map(|token| parse(token))
        .collect::<Option<_>>()?;
    Some(match values.as_slice() {
        [all] => Edges::splat(all.clone()),
        [vertical, horizontal] => Edges::new(
            vertical.clone(),
            horizontal.clone(),
            vertical.clone(),
            horizontal.clone(),
        ),
        [top, horizontal, bottom] => Edges::new(
            top.clone(),
            horizontal.clone(),
            bottom.clone(),
            horizontal.clone(),
        ),
        [top, right, bottom, left] => {
            Edges::new(top.clone(), right.clone(), bottom.clone(), left.clone())
        }
        _ => return None,
    })
}

/// Parses a font family list.
pub(crate) fn parse_font_families(tokens: &[Tok]) -> Option<Vec<FontFamily>> {
    let mut families = Vec::new();
    for part in split_commas(tokens) {
        let part = significant(&part);
        if part.is_empty() {
            continue;
        }
        if part.len() == 1 {
            match part[0] {
                Tok::Str(name) => {
                    families.push(FontFamily::Named(name.clone()));
                    continue;
                }
                Tok::Ident(name) => {
                    families.push(match generic_family(name) {
                        Some(generic) => FontFamily::Generic(generic),
                        None => FontFamily::Named(name.clone()),
                    });
                    continue;
                }
                _ => return None,
            }
        }
        let mut name = String::new();
        for token in part {
            match token {
                Tok::Ident(value) => {
                    if !name.is_empty() {
                        name.push(' ');
                    }
                    name.push_str(value);
                }
                _ => return None,
            }
        }
        if name.is_empty() {
            return None;
        }
        families.push(FontFamily::Named(name));
    }
    if families.is_empty() {
        None
    } else {
        Some(families)
    }
}

fn generic_family(name: &str) -> Option<GenericFontFamily> {
    Some(match name.to_ascii_lowercase().as_str() {
        "serif" => GenericFontFamily::Serif,
        "sans-serif" => GenericFontFamily::SansSerif,
        "monospace" => GenericFontFamily::Monospace,
        "cursive" => GenericFontFamily::Cursive,
        "fantasy" => GenericFontFamily::Fantasy,
        "system-ui" | "ui-sans-serif" => GenericFontFamily::SystemUi,
        _ => return None,
    })
}

/// Parses a 2D background position from keywords and/or lengths.
pub(crate) fn parse_position(tokens: &[Tok]) -> Option<Position2D> {
    #[derive(Clone, Copy)]
    enum Item {
        X(Length),
        Y(Length),
        Flexible(Length),
        Center,
    }

    fn item(token: &Tok) -> Option<Item> {
        if let Some(name) = token.ident() {
            return Some(match name.to_ascii_lowercase().as_str() {
                "left" => Item::X(Length::percent(0.0)),
                "right" => Item::X(Length::percent(100.0)),
                "top" => Item::Y(Length::percent(0.0)),
                "bottom" => Item::Y(Length::percent(100.0)),
                "center" => Item::Center,
                _ => return None,
            });
        }
        parse_length(token).map(Item::Flexible)
    }

    let tokens = significant(tokens);
    let half = Length::percent(50.0);
    match tokens.as_slice() {
        [single] => match item(single)? {
            Item::X(x) => Some(Position2D { x, y: half }),
            Item::Y(y) => Some(Position2D { x: half, y }),
            Item::Flexible(x) => Some(Position2D { x, y: half }),
            Item::Center => Some(Position2D { x: half, y: half }),
        },
        [first, second] => {
            let first = item(first)?;
            let second = item(second)?;
            let (x, y) = match (first, second) {
                (Item::X(x), Item::Y(y)) => (x, y),
                (Item::Y(y), Item::X(x)) => (x, y),
                (Item::X(x), Item::Center) => (x, half),
                (Item::Center, Item::X(x)) => (x, half),
                (Item::Y(y), Item::Center) => (half, y),
                (Item::Center, Item::Y(y)) => (half, y),
                (Item::Center, Item::Center) => (half, half),
                (Item::Flexible(x), Item::Flexible(y)) => (x, y),
                (Item::X(x), Item::Flexible(y)) => (x, y),
                (Item::Flexible(x), Item::Y(y)) => (x, y),
                (Item::Flexible(x), Item::Center) => (x, half),
                (Item::Center, Item::Flexible(y)) => (half, y),
                _ => return None,
            };
            Some(Position2D { x, y })
        }
        _ => None,
    }
}

/// Parses an aspect ratio: `auto`, `16 / 9`, or a decimal number.
pub(crate) fn parse_aspect_ratio(tokens: &[Tok]) -> Option<Option<AspectRatio>> {
    let tokens = significant(tokens);
    if tokens.len() == 1 && tokens[0].ident() == Some("auto") {
        return Some(None);
    }
    let mut numbers = Vec::new();
    for token in &tokens {
        match token {
            Tok::Number(value) => numbers.push(*value),
            Tok::Delim('/') => {}
            _ => return None,
        }
    }
    match numbers.as_slice() {
        [ratio] if *ratio > 0.0 => Some(Some(AspectRatio::new(
            (ratio * 1000.0).round() as u32,
            1000,
        ))),
        [width, height] if *width > 0.0 && *height > 0.0 => {
            if width.fract() == 0.0 && height.fract() == 0.0 {
                Some(Some(AspectRatio::new(*width as u32, *height as u32)))
            } else {
                Some(Some(AspectRatio::new(
                    (width * 1000.0).round() as u32,
                    (height * 1000.0).round() as u32,
                )))
            }
        }
        _ => None,
    }
}
