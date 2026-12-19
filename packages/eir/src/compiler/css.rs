//! Stylesheet parsing: qualified rules, declarations, `@media`,
//! `@container`, and compile-time `@supports` evaluation.

use crate::model::{
    AspectRatio, CompareOp, Condition, ContainerFeature, ContainerQuery, Fixed256, MediaFeature,
    MediaQuery, MediaType, Orientation, PreferredColorScheme, ReducedMotionPreference,
};

use super::properties::parse_property;
use super::selector::{Selector, parse_selector_list};
use super::values::{Tok, parse_length, significant, split_commas, tokenize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Origin {
    UserAgent,
    Author,
}

#[derive(Debug, Clone)]
pub(crate) struct RuleDecl {
    pub(crate) entry: super::properties::PropertyEntry,
    pub(crate) important: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct StyleRule {
    pub(crate) selectors: Vec<Selector>,
    pub(crate) conditions: Vec<Condition>,
    pub(crate) declarations: Vec<RuleDecl>,
    pub(crate) origin: Origin,
    pub(crate) order: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct ParsedDeclarations {
    pub(crate) declarations: Vec<RuleDecl>,
    pub(crate) warnings: Vec<String>,
    pub(crate) rejections: Vec<String>,
}

impl ParsedDeclarations {
    fn new() -> Self {
        Self {
            declarations: Vec::new(),
            warnings: Vec::new(),
            rejections: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub(crate) struct ParsedStylesheet {
    pub(crate) rules: Vec<StyleRule>,
    pub(crate) warnings: Vec<String>,
    pub(crate) rejections: Vec<String>,
    pub(crate) next_order: u32,
}

/// Parses a declaration block (the contents of a style rule or a `style`
/// attribute) into flattened longhand entries with `!important` flags.
pub(crate) fn parse_declaration_block(tokens: &[Tok]) -> ParsedDeclarations {
    let mut out = ParsedDeclarations::new();
    for segment in split_top_level(tokens, |token| matches!(token, Tok::Semicolon)) {
        if significant(segment).is_empty() {
            continue;
        }
        let Some(colon) = segment.iter().position(|token| matches!(token, Tok::Colon)) else {
            out.warnings
                .push("ignored malformed CSS declaration".to_string());
            continue;
        };
        let name_tokens = significant(&segment[..colon]);
        let name = match name_tokens.as_slice() {
            [Tok::Ident(name)] => (*name).clone(),
            _ => {
                out.warnings
                    .push("ignored CSS declaration with invalid property name".to_string());
                continue;
            }
        };
        let value_tokens = &segment[colon + 1..];
        let sig_indices: Vec<usize> = value_tokens
            .iter()
            .enumerate()
            .filter(|(_, token)| !token.is_trivia())
            .map(|(index, _)| index)
            .collect();
        let mut important = false;
        let mut value_end = value_tokens.len();
        if sig_indices.len() >= 2 {
            let last_index = sig_indices[sig_indices.len() - 1];
            let prev_index = sig_indices[sig_indices.len() - 2];
            if let Tok::Ident(word) = &value_tokens[last_index]
                && word.eq_ignore_ascii_case("important")
                && matches!(value_tokens[prev_index], Tok::Delim('!'))
            {
                important = true;
                value_end = prev_index;
            }
        }
        let lower_name = name.to_ascii_lowercase();
        if lower_name.starts_with("animation")
            || lower_name.starts_with("transition")
            || matches!(lower_name.as_str(), "behavior" | "-moz-binding")
        {
            out.rejections.push(format!(
                "CSS property `{name}` is outside the EIR content contract (no animations/scripting)"
            ));
            continue;
        }
        let parsed = parse_property(&name, &value_tokens[..value_end]);
        out.warnings.extend(parsed.warnings);
        for entry in parsed.entries {
            out.declarations.push(RuleDecl { entry, important });
        }
    }
    out
}

pub(crate) fn parse_declaration_list(source: &str) -> ParsedDeclarations {
    parse_declaration_block(&tokenize(source))
}

fn split_top_level(tokens: &[Tok], separator: impl Fn(&Tok) -> bool) -> Vec<&[Tok]> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (index, token) in tokens.iter().enumerate() {
        if separator(token) {
            parts.push(&tokens[start..index]);
            start = index + 1;
        }
    }
    parts.push(&tokens[start..]);
    parts
}

/// Parses a stylesheet at the given origin and starting cascade order.
pub(crate) fn parse_stylesheet(
    source: &str,
    origin: Origin,
    next_order: u32,
) -> Result<ParsedStylesheet, String> {
    let tokens = tokenize(source);
    let mut out = ParsedStylesheet {
        rules: Vec::new(),
        warnings: Vec::new(),
        rejections: Vec::new(),
        next_order,
    };
    parse_rule_list(&tokens, origin, &[], &mut out)?;
    Ok(out)
}

fn parse_rule_list(
    tokens: &[Tok],
    origin: Origin,
    conditions: &[Condition],
    out: &mut ParsedStylesheet,
) -> Result<(), String> {
    let mut index = 0;
    while index < tokens.len() {
        while index < tokens.len() && tokens[index].is_trivia() {
            index += 1;
        }
        if index >= tokens.len() {
            break;
        }
        if let Tok::AtKeyword(name) = &tokens[index] {
            let name = name.to_ascii_lowercase();
            index += 1;
            let prelude_start = index;
            while index < tokens.len() && !matches!(tokens[index], Tok::Curly(_) | Tok::Semicolon) {
                index += 1;
            }
            let prelude = &tokens[prelude_start..index];
            if index >= tokens.len() || matches!(tokens[index], Tok::Semicolon) {
                if index < tokens.len() {
                    index += 1;
                }
                match name.as_str() {
                    "import" => {
                        return Err(
                            "CSS @import is not supported; supply sanitized inline CSS and let the host resolve resources"
                                .to_string(),
                        );
                    }
                    "charset" | "namespace" => {}
                    _ => out
                        .warnings
                        .push(format!("ignored CSS at-rule `@{name}` without a block")),
                }
                continue;
            }
            let Tok::Curly(block) = &tokens[index] else {
                unreachable!()
            };
            index += 1;
            match name.as_str() {
                "media" => {
                    let condition = parse_media_condition(prelude);
                    if is_always_false(&condition) {
                        // Rules under a condition that can never hold are omitted.
                        let mut scratch = ParsedStylesheet {
                            rules: Vec::new(),
                            warnings: Vec::new(),
                            rejections: Vec::new(),
                            next_order: out.next_order,
                        };
                        let mut nested = conditions.to_vec();
                        nested.push(condition);
                        parse_rule_list(block, origin, &nested, &mut scratch)?;
                        out.warnings.extend(scratch.warnings);
                        out.rejections.extend(scratch.rejections);
                    } else {
                        let mut nested = conditions.to_vec();
                        if condition != Condition::Always {
                            nested.push(condition);
                        }
                        parse_rule_list(block, origin, &nested, out)?;
                    }
                }
                "container" => {
                    let condition = parse_container_condition(prelude);
                    if is_always_false(&condition) {
                        let mut scratch = ParsedStylesheet {
                            rules: Vec::new(),
                            warnings: Vec::new(),
                            rejections: Vec::new(),
                            next_order: out.next_order,
                        };
                        let mut nested = conditions.to_vec();
                        nested.push(condition);
                        parse_rule_list(block, origin, &nested, &mut scratch)?;
                        out.warnings.extend(scratch.warnings);
                        out.rejections.extend(scratch.rejections);
                    } else {
                        let mut nested = conditions.to_vec();
                        nested.push(condition);
                        parse_rule_list(block, origin, &nested, out)?;
                    }
                }
                "supports" => {
                    if supports_condition(prelude) {
                        parse_rule_list(block, origin, conditions, out)?;
                    } else {
                        let mut scratch = ParsedStylesheet {
                            rules: Vec::new(),
                            warnings: Vec::new(),
                            rejections: Vec::new(),
                            next_order: out.next_order,
                        };
                        parse_rule_list(block, origin, conditions, &mut scratch)?;
                        out.warnings.extend(scratch.warnings);
                        out.rejections.extend(scratch.rejections);
                    }
                }
                "keyframes" | "-webkit-keyframes" | "-moz-keyframes" => {
                    return Err(
                        "CSS animations (@keyframes) are outside the EIR content contract"
                            .to_string(),
                    );
                }
                "font-face" => {
                    out.warnings.push(
                        "ignored @font-face; EIR resolves fonts through host font lookup"
                            .to_string(),
                    );
                }
                "page" | "counter-style" | "property" | "layer" | "scope" | "starting-style" => {
                    out.warnings.push(format!(
                        "ignored unsupported CSS at-rule `@{name}` and its block"
                    ));
                }
                _ => {
                    out.warnings
                        .push(format!("ignored unknown CSS at-rule `@{name}`"));
                }
            }
            continue;
        }

        // Qualified rule: prelude up to the next top-level `{...}` block.
        let prelude_start = index;
        while index < tokens.len() && !matches!(tokens[index], Tok::Curly(_)) {
            index += 1;
        }
        if index >= tokens.len() {
            out.warnings
                .push("ignored unterminated CSS rule at end of stylesheet".to_string());
            break;
        }
        let prelude = &tokens[prelude_start..index];
        let Tok::Curly(block) = &tokens[index] else {
            unreachable!()
        };
        index += 1;

        let selectors = match parse_selector_list(prelude) {
            Some(selectors) => selectors
                .into_iter()
                .filter(Selector::is_supported)
                .collect::<Vec<_>>(),
            None => {
                out.warnings
                    .push("ignored CSS rule with invalid selector".to_string());
                continue;
            }
        };
        if selectors.is_empty() {
            out.warnings.push(
                "ignored CSS rule whose selectors depend on runtime state or unsupported features"
                    .to_string(),
            );
            continue;
        }
        let parsed = parse_declaration_block(block);
        out.warnings.extend(parsed.warnings);
        out.rejections.extend(parsed.rejections);
        if parsed.declarations.is_empty() {
            continue;
        }
        out.rules.push(StyleRule {
            selectors,
            conditions: conditions.to_vec(),
            declarations: parsed.declarations,
            origin,
            order: out.next_order,
        });
        out.next_order += 1;
    }
    Ok(())
}

/// Combines a rule's enclosing conditions into one normalized condition.
pub(crate) fn combined_condition(conditions: &[Condition]) -> Condition {
    let mut flat = Vec::new();
    fn push_flat(condition: &Condition, out: &mut Vec<Condition>) {
        match condition {
            Condition::Always => {}
            Condition::All(inner) => {
                for item in inner {
                    push_flat(item, out);
                }
            }
            other => out.push(other.clone()),
        }
    }
    for condition in conditions {
        push_flat(condition, &mut flat);
    }
    match flat.len() {
        0 => Condition::Always,
        1 => flat.pop().unwrap(),
        _ => Condition::All(flat),
    }
}

fn false_condition() -> Condition {
    Condition::Any(Vec::new())
}

fn is_always_false(condition: &Condition) -> bool {
    match condition {
        Condition::Any(items) => items.is_empty() || items.iter().all(is_always_false),
        Condition::All(items) => items.iter().any(is_always_false),
        _ => false,
    }
}

fn is_always_true(condition: &Condition) -> bool {
    match condition {
        Condition::Always => true,
        Condition::Any(items) => items.iter().any(is_always_true),
        Condition::All(items) => items.iter().all(is_always_true),
        Condition::Media(query) => query.media_type.is_none() && query.features.is_empty(),
        Condition::Not(inner) => is_always_false(inner),
        _ => false,
    }
}

/// Parses a `@media` prelude into a condition. Unsupported features make the
/// query evaluate false (or true under `not`), matching browser behavior for
/// unknown media features.
pub(crate) fn parse_media_condition(prelude: &[Tok]) -> Condition {
    let parts = split_commas(prelude);
    let mut queries = Vec::new();
    for part in parts {
        let condition = parse_media_query(&part);
        if is_always_true(&condition) {
            return Condition::Always;
        }
        queries.push(condition);
    }
    if queries.is_empty() {
        return false_condition();
    }
    if queries.len() == 1 {
        return queries.pop().unwrap();
    }
    Condition::Any(queries)
}

fn parse_media_query(part: &[Tok]) -> Condition {
    let tokens: Vec<&Tok> = part.iter().filter(|token| !token.is_trivia()).collect();
    if tokens.is_empty() {
        return false_condition();
    }
    let mut index = 0;
    let mut negated = false;
    if let Tok::Ident(name) = tokens[index]
        && name.eq_ignore_ascii_case("not")
    {
        negated = true;
        index += 1;
    } else if let Tok::Ident(name) = tokens[index]
        && name.eq_ignore_ascii_case("only")
    {
        index += 1;
    }
    if index >= tokens.len() {
        return false_condition();
    }
    let mut media_type: Option<MediaType> = None;
    let mut features = Vec::new();
    let mut unsupported = false;
    let mut saw_media_type = false;
    let mut expect_term = true;

    while index < tokens.len() {
        match tokens[index] {
            Tok::Ident(name) if name.eq_ignore_ascii_case("and") => {
                if expect_term {
                    return false_condition();
                }
                index += 1;
                expect_term = true;
                continue;
            }
            Tok::Ident(name) if !saw_media_type && expect_term => {
                saw_media_type = true;
                expect_term = false;
                index += 1;
                match name.to_ascii_lowercase().as_str() {
                    "all" => {}
                    "screen" => media_type = Some(MediaType::Screen),
                    "print" => media_type = Some(MediaType::Print),
                    _ => unsupported = true,
                }
            }
            Tok::Paren(inner) if expect_term => {
                expect_term = false;
                index += 1;
                match parse_media_features(inner) {
                    Ok(mut parsed) => features.append(&mut parsed),
                    Err(()) => unsupported = true,
                }
            }
            _ => return false_condition(),
        }
    }
    if expect_term && (features.is_empty() && !saw_media_type) {
        return false_condition();
    }
    if expect_term {
        // Trailing `and`.
        return false_condition();
    }
    let base = if unsupported {
        false_condition()
    } else if media_type.is_none() && features.is_empty() {
        Condition::Always
    } else {
        Condition::Media(MediaQuery {
            media_type,
            features,
        })
    };
    if negated {
        Condition::Not(Box::new(base))
    } else {
        base
    }
}

fn parse_media_features(inner: &[Tok]) -> Result<Vec<MediaFeature>, ()> {
    let tokens: Vec<&Tok> = inner.iter().filter(|token| !token.is_trivia()).collect();
    if tokens.is_empty() {
        return Err(());
    }
    if let Some(colon) = tokens.iter().position(|token| matches!(token, Tok::Colon)) {
        let name_tokens = &tokens[..colon];
        let value_tokens = &tokens[colon + 1..];
        if name_tokens.len() != 1 {
            return Err(());
        }
        let Tok::Ident(name) = name_tokens[0] else {
            return Err(());
        };
        let name = name.to_ascii_lowercase();
        let feature = parse_named_media_feature(&name, value_tokens)?;
        return Ok(vec![feature]);
    }
    parse_media_range(&tokens)
}

/// Parses modern range syntax (`width >= 500px`, `400px < width <= 800px`).
fn parse_media_range(tokens: &[&Tok]) -> Result<Vec<MediaFeature>, ()> {
    let (operands, ops) = split_range(tokens)?;
    let operand_slices: Vec<&[&Tok]> = operands.iter().map(Vec::as_slice).collect();
    match (operand_slices.as_slice(), ops.as_slice()) {
        ([left], []) => {
            let name = feature_name(left)?;
            parse_named_media_feature(name, &[]).map(|feature| vec![feature])
        }
        ([left, right], [op]) => {
            if let Some(name) = slice_single_ident(left).map(|n| n.to_ascii_lowercase())
                && is_media_feature_name(&name)
            {
                Ok(vec![parse_media_feature_value(&name, right)?.with_op(*op)])
            } else if let Some(name) = slice_single_ident(right).map(|n| n.to_ascii_lowercase())
                && is_media_feature_name(&name)
            {
                Ok(vec![
                    parse_media_feature_value(&name, left)?.with_op(flip_op(*op)),
                ])
            } else {
                Err(())
            }
        }
        ([left, middle, right], [left_op, right_op]) => {
            let name = feature_name(middle)?.to_string();
            let left_feature = parse_media_feature_value(&name, left)?;
            let right_feature = parse_media_feature_value(&name, right)?;
            Ok(vec![
                left_feature.with_op(flip_op(*left_op)),
                right_feature.with_op(*right_op),
            ])
        }
        _ => Err(()),
    }
}

fn slice_single_ident<'a>(tokens: &[&'a Tok]) -> Option<&'a str> {
    if tokens.len() == 1 {
        tokens[0].ident()
    } else {
        None
    }
}

fn feature_name<'a>(operand: &[&'a Tok]) -> Result<&'a str, ()> {
    slice_single_ident(operand).ok_or(())
}

fn is_media_feature_name(name: &str) -> bool {
    matches!(
        name,
        "width"
            | "height"
            | "aspect-ratio"
            | "orientation"
            | "resolution"
            | "prefers-color-scheme"
            | "prefers-reduced-motion"
    )
}

fn is_container_feature_name(name: &str) -> bool {
    matches!(
        name,
        "width" | "height" | "inline-size" | "block-size" | "aspect-ratio" | "orientation"
    )
}

/// Splits a range expression into operands and comparison operators. Tokens
/// between operators are grouped as operands; `<=` and `>=` are two tokens.
fn split_range<'a>(tokens: &[&'a Tok]) -> Result<(Vec<Vec<&'a Tok>>, Vec<CompareOp>), ()> {
    let mut operands: Vec<Vec<&'a Tok>> = Vec::new();
    let mut ops: Vec<CompareOp> = Vec::new();
    let mut start = 0;
    let mut index = 0;
    while index < tokens.len() {
        if let Tok::Delim(ch) = tokens[index]
            && matches!(ch, '<' | '>' | '=')
        {
            if start == index {
                return Err(());
            }
            operands.push(tokens[start..index].to_vec());
            let mut op = match ch {
                '<' => CompareOp::Less,
                '>' => CompareOp::Greater,
                _ => CompareOp::Equal,
            };
            let mut consumed = 1;
            if index + 1 < tokens.len()
                && matches!(tokens[index + 1], Tok::Delim('='))
                && !matches!(ch, '=')
            {
                op = match ch {
                    '<' => CompareOp::LessOrEqual,
                    '>' => CompareOp::GreaterOrEqual,
                    _ => unreachable!(),
                };
                consumed = 2;
            }
            ops.push(op);
            index += consumed;
            start = index;
        } else {
            index += 1;
        }
    }
    if start == tokens.len() {
        return Err(());
    }
    operands.push(tokens[start..].to_vec());
    if operands.len() != ops.len() + 1 {
        return Err(());
    }
    Ok((operands, ops))
}

/// A media feature before its comparison operator is attached.
fn parse_named_media_feature(name: &str, value: &[&Tok]) -> Result<MediaFeature, ()> {
    let (op, base_name) = if let Some(rest) = name.strip_prefix("min-") {
        (CompareOp::GreaterOrEqual, rest)
    } else if let Some(rest) = name.strip_prefix("max-") {
        (CompareOp::LessOrEqual, rest)
    } else {
        (CompareOp::Equal, name)
    };
    parse_media_feature_value(base_name, value).map(|feature| feature.with_op(op))
}

fn parse_media_feature_value(name: &str, value: &[&Tok]) -> Result<MediaFeature, ()> {
    match name {
        "width" => Ok(MediaFeature::Width {
            op: CompareOp::Equal,
            value: parse_media_length(value)?,
        }),
        "height" => Ok(MediaFeature::Height {
            op: CompareOp::Equal,
            value: parse_media_length(value)?,
        }),
        "aspect-ratio" => Ok(MediaFeature::AspectRatio {
            op: CompareOp::Equal,
            ratio: parse_ratio(value)?,
        }),
        "orientation" => {
            if value.len() != 1 {
                return Err(());
            }
            let name = value[0].ident().ok_or(())?.to_ascii_lowercase();
            let orientation = match name.as_str() {
                "portrait" => Orientation::Portrait,
                "landscape" => Orientation::Landscape,
                _ => return Err(()),
            };
            Ok(MediaFeature::Orientation { orientation })
        }
        "resolution" => Ok(MediaFeature::Resolution {
            op: CompareOp::Equal,
            dppx: parse_resolution(value)?,
        }),
        "prefers-color-scheme" => {
            if value.len() != 1 {
                return Err(());
            }
            let scheme = match value[0].ident().ok_or(())?.to_ascii_lowercase().as_str() {
                "light" => PreferredColorScheme::Light,
                "dark" => PreferredColorScheme::Dark,
                "no-preference" => PreferredColorScheme::NoPreference,
                _ => return Err(()),
            };
            Ok(MediaFeature::PrefersColorScheme { scheme })
        }
        "prefers-reduced-motion" => {
            if value.len() != 1 {
                return Err(());
            }
            let preference = match value[0].ident().ok_or(())?.to_ascii_lowercase().as_str() {
                "no-preference" => ReducedMotionPreference::NoPreference,
                "reduce" => ReducedMotionPreference::Reduce,
                _ => return Err(()),
            };
            Ok(MediaFeature::PrefersReducedMotion { preference })
        }
        _ => Err(()),
    }
}

impl MediaFeature {
    fn with_op(self, op: CompareOp) -> Self {
        match self {
            Self::Width { value, .. } => Self::Width { op, value },
            Self::Height { value, .. } => Self::Height { op, value },
            Self::AspectRatio { ratio, .. } => Self::AspectRatio { op, ratio },
            Self::Resolution { dppx, .. } => Self::Resolution { op, dppx },
            other => other,
        }
    }
}

fn flip_op(op: CompareOp) -> CompareOp {
    match op {
        CompareOp::Less => CompareOp::Greater,
        CompareOp::LessOrEqual => CompareOp::GreaterOrEqual,
        CompareOp::Equal => CompareOp::Equal,
        CompareOp::GreaterOrEqual => CompareOp::LessOrEqual,
        CompareOp::Greater => CompareOp::Less,
    }
}

fn parse_media_length(tokens: &[&Tok]) -> Result<Fixed256, ()> {
    if tokens.len() != 1 {
        return Err(());
    }
    let token = tokens[0];
    if matches!(token, Tok::Number(value) if *value == 0.0) {
        return Ok(Fixed256::ZERO);
    }
    let length = parse_length(token).ok_or(())?;
    resolve_static_length(length).ok_or(())
}

/// Resolves a length at compile time for media queries (which cannot depend on
/// a layout box). Relative units use the CSS initial font size.
fn resolve_static_length(length: crate::model::Length) -> Option<Fixed256> {
    use crate::model::Length;
    let px = match length {
        Length::Px(v) => v.to_px(),
        Length::Percent(_) => return None,
        Length::Em(v) | Length::Rem(v) => v.to_number() * 16.0,
        Length::Ch(v) => v.to_number() * 8.0,
        Length::Vw(_) | Length::Vh(_) | Length::Vmin(_) | Length::Vmax(_) => return None,
    };
    if !px.is_finite() {
        return None;
    }
    Some(Fixed256::from_px(px))
}

fn parse_resolution(tokens: &[&Tok]) -> Result<Fixed256, ()> {
    if tokens.len() != 1 {
        return Err(());
    }
    let Tok::Dimension(value, unit) = tokens[0] else {
        return Err(());
    };
    let dppx = match unit.to_ascii_lowercase().as_str() {
        "dppx" | "x" => *value,
        "dpi" => *value / 96.0,
        "dpcm" => *value * 2.54 / 96.0,
        _ => return Err(()),
    };
    if !dppx.is_finite() {
        return Err(());
    }
    Ok(Fixed256::from_number(dppx))
}

fn parse_ratio(tokens: &[&Tok]) -> Result<AspectRatio, ()> {
    let tokens: Vec<&Tok> = tokens.iter().copied().filter(|t| !t.is_trivia()).collect();
    match tokens.as_slice() {
        [Tok::Number(value)] if *value > 0.0 => {
            if value.fract() == 0.0 {
                Ok(AspectRatio::new(*value as u32, 1))
            } else {
                Ok(AspectRatio::new((value * 1000.0).round() as u32, 1000))
            }
        }
        [Tok::Number(width), Tok::Delim('/'), Tok::Number(height)]
            if *width > 0.0 && *height > 0.0 =>
        {
            if width.fract() == 0.0 && height.fract() == 0.0 {
                Ok(AspectRatio::new(*width as u32, *height as u32))
            } else {
                Ok(AspectRatio::new(
                    (width * 1000.0).round() as u32,
                    (height * 1000.0).round() as u32,
                ))
            }
        }
        [Tok::Number(width), Tok::Number(height)] if *width > 0.0 && *height > 0.0 => {
            Ok(AspectRatio::new(
                (width * 1000.0).round() as u32,
                (height * 1000.0).round() as u32,
            ))
        }
        _ => Err(()),
    }
}

/// Parses a `@container` prelude.
pub(crate) fn parse_container_condition(prelude: &[Tok]) -> Condition {
    let sig: Vec<&Tok> = prelude.iter().filter(|token| !token.is_trivia()).collect();
    if sig.is_empty() {
        return false_condition();
    }
    let mut index = 0;
    let mut negated = false;
    if let Tok::Ident(name) = sig[index]
        && name.eq_ignore_ascii_case("not")
    {
        negated = true;
        index += 1;
    }
    let mut name: Option<String> = None;
    if index < sig.len()
        && let Tok::Ident(ident) = sig[index]
        && !ident.eq_ignore_ascii_case("not")
        && !ident.eq_ignore_ascii_case("and")
    {
        name = Some(ident.clone());
        index += 1;
    }
    if index >= sig.len() {
        return false_condition();
    }
    let mut features = Vec::new();
    let mut unsupported = false;
    let mut expect_term = true;
    while index < sig.len() {
        match sig[index] {
            Tok::Ident(word) if word.eq_ignore_ascii_case("and") => {
                if expect_term {
                    return false_condition();
                }
                expect_term = true;
                index += 1;
            }
            Tok::Paren(inner) if expect_term => {
                expect_term = false;
                index += 1;
                match parse_container_features(inner) {
                    Ok(mut parsed) => features.append(&mut parsed),
                    Err(()) => unsupported = true,
                }
            }
            _ => return false_condition(),
        }
    }
    if expect_term || (features.is_empty() && !unsupported) {
        return false_condition();
    }
    let base = if unsupported {
        false_condition()
    } else {
        Condition::Container(ContainerQuery { name, features })
    };
    if negated {
        Condition::Not(Box::new(base))
    } else {
        base
    }
}

fn parse_container_features(inner: &[Tok]) -> Result<Vec<ContainerFeature>, ()> {
    let tokens: Vec<&Tok> = inner.iter().filter(|token| !token.is_trivia()).collect();
    if tokens.is_empty() {
        return Err(());
    }
    if let Some(colon) = tokens.iter().position(|token| matches!(token, Tok::Colon)) {
        if colon != 1 {
            return Err(());
        }
        let Tok::Ident(name) = tokens[0] else {
            return Err(());
        };
        let name = name.to_ascii_lowercase();
        let value = &tokens[colon + 1..];
        let (op, base_name) = if let Some(rest) = name.strip_prefix("min-") {
            (CompareOp::GreaterOrEqual, rest)
        } else if let Some(rest) = name.strip_prefix("max-") {
            (CompareOp::LessOrEqual, rest)
        } else {
            (CompareOp::Equal, name.as_str())
        };
        let feature = parse_container_feature_value(base_name, value)?;
        return Ok(vec![container_feature_with_op(feature, op)]);
    }
    parse_container_range(&tokens)
}

fn parse_container_range(tokens: &[&Tok]) -> Result<Vec<ContainerFeature>, ()> {
    let (operands, ops) = split_range(tokens)?;
    match (operands.as_slice(), ops.as_slice()) {
        ([single], []) => {
            let name = feature_name(single)?;
            let feature = parse_container_feature_value(name, &[])?;
            Ok(vec![feature])
        }
        ([left, right], [op]) => {
            if let Some(name) = slice_single_ident(left).map(|n| n.to_ascii_lowercase())
                && is_container_feature_name(&name)
            {
                Ok(vec![container_feature_with_op(
                    parse_container_feature_value(&name, right)?,
                    *op,
                )])
            } else if let Some(name) = slice_single_ident(right).map(|n| n.to_ascii_lowercase())
                && is_container_feature_name(&name)
            {
                Ok(vec![container_feature_with_op(
                    parse_container_feature_value(&name, left)?,
                    flip_op(*op),
                )])
            } else {
                Err(())
            }
        }
        ([left, middle, right], [left_op, right_op]) => {
            let name = feature_name(middle)?.to_string();
            let left_feature = parse_container_feature_value(&name, left)?;
            let right_feature = parse_container_feature_value(&name, right)?;
            Ok(vec![
                container_feature_with_op(left_feature, flip_op(*left_op)),
                container_feature_with_op(right_feature, *right_op),
            ])
        }
        _ => Err(()),
    }
}

fn parse_container_feature_value(name: &str, value: &[&Tok]) -> Result<ContainerFeature, ()> {
    match name {
        "width" => Ok(ContainerFeature::Width {
            op: CompareOp::Equal,
            value: parse_container_length(value)?,
        }),
        "height" => Ok(ContainerFeature::Height {
            op: CompareOp::Equal,
            value: parse_container_length(value)?,
        }),
        "inline-size" => Ok(ContainerFeature::InlineSize {
            op: CompareOp::Equal,
            value: parse_container_length(value)?,
        }),
        "block-size" => Ok(ContainerFeature::BlockSize {
            op: CompareOp::Equal,
            value: parse_container_length(value)?,
        }),
        "aspect-ratio" => Ok(ContainerFeature::AspectRatio {
            op: CompareOp::Equal,
            ratio: parse_ratio(value)?,
        }),
        "orientation" => {
            if value.len() != 1 {
                return Err(());
            }
            let orientation = match value[0].ident().ok_or(())?.to_ascii_lowercase().as_str() {
                "portrait" => Orientation::Portrait,
                "landscape" => Orientation::Landscape,
                _ => return Err(()),
            };
            Ok(ContainerFeature::Orientation { orientation })
        }
        _ => Err(()),
    }
}

fn parse_container_length(tokens: &[&Tok]) -> Result<crate::model::Length, ()> {
    if tokens.len() != 1 {
        return Err(());
    }
    let token = tokens[0];
    if matches!(token, Tok::Number(value) if *value == 0.0) {
        return Ok(crate::model::Length::zero());
    }
    parse_length(token).ok_or(())
}

fn container_feature_with_op(feature: ContainerFeature, op: CompareOp) -> ContainerFeature {
    match feature {
        ContainerFeature::Width { value, .. } => ContainerFeature::Width { op, value },
        ContainerFeature::Height { value, .. } => ContainerFeature::Height { op, value },
        ContainerFeature::InlineSize { value, .. } => ContainerFeature::InlineSize { op, value },
        ContainerFeature::BlockSize { value, .. } => ContainerFeature::BlockSize { op, value },
        ContainerFeature::AspectRatio { ratio, .. } => ContainerFeature::AspectRatio { op, ratio },
        other => other,
    }
}

/// Evaluates an `@supports` condition at compile time against the properties
/// and selectors the EIR compiler supports.
pub(crate) fn supports_condition(prelude: &[Tok]) -> bool {
    let mut parser = SupportsParser {
        tokens: prelude,
        pos: 0,
    };
    let result = parser.parse_or();
    result && parser.at_end()
}

struct SupportsParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl SupportsParser<'_> {
    fn skip_trivia(&mut self) {
        while self
            .tokens
            .get(self.pos)
            .is_some_and(|token| token.is_trivia())
        {
            self.pos += 1;
        }
    }

    fn at_end(&mut self) -> bool {
        self.skip_trivia();
        self.pos >= self.tokens.len()
    }

    fn consume_ident(&mut self, expected: &str) -> bool {
        self.skip_trivia();
        if let Some(Tok::Ident(name)) = self.tokens.get(self.pos)
            && name.eq_ignore_ascii_case(expected)
        {
            self.pos += 1;
            return true;
        }
        false
    }

    fn parse_or(&mut self) -> bool {
        let mut value = self.parse_and();
        while self.consume_ident("or") {
            let right = self.parse_and();
            value = value || right;
        }
        value
    }

    fn parse_and(&mut self) -> bool {
        let mut value = self.parse_not();
        while self.consume_ident("and") {
            let right = self.parse_not();
            value = value && right;
        }
        value
    }

    fn parse_not(&mut self) -> bool {
        if self.consume_ident("not") {
            return !self.parse_in_parens();
        }
        self.parse_in_parens()
    }

    fn parse_in_parens(&mut self) -> bool {
        self.skip_trivia();
        let Some(token) = self.tokens.get(self.pos) else {
            return false;
        };
        match token {
            Tok::Paren(inner) => {
                self.pos += 1;
                let inner = inner.clone();
                support_in_parens(&inner)
            }
            Tok::Function(name, args) => {
                let name = name.to_ascii_lowercase();
                let args = args.clone();
                self.pos += 1;
                if name == "selector" {
                    parse_selector_list(&args)
                        .is_some_and(|list| list.iter().any(Selector::is_supported))
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}

fn support_in_parens(tokens: &[Tok]) -> bool {
    let sig = significant(tokens);
    if sig.is_empty() {
        return false;
    }
    let has_colon = tokens.iter().any(|token| matches!(token, Tok::Colon));
    if has_colon {
        let parsed = parse_declaration_block(tokens);
        return !parsed.declarations.is_empty() && parsed.warnings.is_empty();
    }
    // Nested condition.
    let mut parser = SupportsParser { tokens, pos: 0 };
    let value = parser.parse_or();
    value && parser.at_end()
}
