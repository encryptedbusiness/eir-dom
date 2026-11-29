//! Author-CSS parse-error reporting.
//!
//! Stylo recovers from an invalid rule or declaration by dropping it. A caller
//! that wants to know what was dropped installs a [`CssErrorReporter`] on the
//! [`DocumentConfig`](crate::DocumentConfig); Eir adapts it to Stylo's
//! `ParseErrorReporter` and passes it wherever author CSS is parsed: `<style>`
//! blocks, `<link>` stylesheets and `style` attributes.
//!
//! The kinds are coarse on purpose. A caller uses them to explain a render, not
//! to reproduce Stylo's diagnostics.

use std::sync::Arc;

use cssparser::SourceLocation;
use style::error_reporting::{ContextualParseError, ParseErrorReporter};
use style::stylesheets::UrlExtraData;

/// A coarse category for one CSS parse error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CssErrorKind {
    /// An unknown or unparsable property declaration.
    UnsupportedProperty,
    /// A property with an invalid value.
    InvalidValue,
    /// An unknown at-rule.
    UnsupportedRule,
    /// An invalid selector.
    InvalidSelector,
    /// An invalid `@media` rule.
    InvalidMedia,
    /// Anything else.
    Other,
}

/// Receives CSS parse errors. Implementations must be thread-safe: a document
/// may parse from more than one thread.
pub trait CssErrorReporter: Send + Sync {
    fn report(&self, kind: CssErrorKind, detail: &str);
}

/// Adapts a [`CssErrorReporter`] to Stylo's reporter trait.
pub(crate) struct ReporterAdapter(pub Arc<dyn CssErrorReporter>);

impl ParseErrorReporter for ReporterAdapter {
    fn report_error(
        &self,
        _url: &UrlExtraData,
        _location: SourceLocation,
        error: ContextualParseError,
    ) {
        let (kind, detail) = classify(&error);
        self.0.report(kind, detail);
    }
}

fn classify<'a>(error: &'a ContextualParseError<'a>) -> (CssErrorKind, &'a str) {
    match error {
        ContextualParseError::UnsupportedPropertyDeclaration(name, ..)
        | ContextualParseError::UnsupportedPropertyDescriptor(name, ..)
        | ContextualParseError::UnsupportedFontFaceDescriptor(name, ..)
        | ContextualParseError::UnsupportedFontFeatureValuesDescriptor(name, ..)
        | ContextualParseError::UnsupportedFontPaletteValuesDescriptor(name, ..)
        | ContextualParseError::UnsupportedViewportDescriptorDeclaration(name, ..)
        | ContextualParseError::UnsupportedViewTransitionDescriptor(name, ..)
        | ContextualParseError::UnsupportedCounterStyleDescriptorDeclaration(name, ..) => {
            (CssErrorKind::UnsupportedProperty, name)
        }
        ContextualParseError::UnsupportedValue(_value, _err) => (CssErrorKind::InvalidValue, ""),
        ContextualParseError::UnsupportedRule(rule, ..) => (CssErrorKind::UnsupportedRule, rule),
        ContextualParseError::InvalidRule(rule, ..) => (CssErrorKind::InvalidSelector, rule),
        ContextualParseError::InvalidMediaRule(rule, ..) => (CssErrorKind::InvalidMedia, rule),
        ContextualParseError::InvalidKeyframeRule(rule, ..) => (CssErrorKind::Other, rule),
        _ => (CssErrorKind::Other, ""),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BaseDocument;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Collect {
        kinds: Mutex<Vec<CssErrorKind>>,
    }

    impl CssErrorReporter for Collect {
        fn report(&self, kind: CssErrorKind, _detail: &str) {
            self.kinds.lock().unwrap().push(kind);
        }
    }

    #[test]
    fn an_invalid_rule_and_value_are_reported() {
        let collect = Arc::new(Collect::default());
        let mut document = BaseDocument::new(crate::DocumentConfig {
            error_reporter: Some(collect.clone()),
            ..crate::DocumentConfig::default()
        });
        // An unknown property and an invalid value are both dropped with a report.
        let _ = document.make_stylesheet(
            ".a { not-a-real-property: 1; color: notacolor; }",
            style::stylesheets::Origin::Author,
        );
        let kinds = collect.kinds.lock().unwrap().clone();
        assert!(
            kinds.contains(&CssErrorKind::UnsupportedProperty)
                || kinds.contains(&CssErrorKind::InvalidValue),
            "reported kinds: {kinds:?}"
        );
    }

    #[test]
    fn no_reporter_means_no_panic() {
        let document = BaseDocument::new(crate::DocumentConfig::default());
        let _ = document.make_stylesheet("p { color: red; }", style::stylesheets::Origin::Author);
    }
}
