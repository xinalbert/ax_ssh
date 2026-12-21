//! Bundled egui interface messages. The config crate owns locale selection.

use std::borrow::Cow;

use anyhow::{Context, Result, anyhow};
use fluent_bundle::{FluentBundle, FluentResource};

type Bundle = FluentBundle<FluentResource>;

const ENGLISH: &str = include_str!("../../../../translations/en/egui.ftl");

const CATALOGS: &[(&str, &str)] = &[
    ("de", include_str!("../../../../translations/de/egui.ftl")),
    (
        "en-GB",
        include_str!("../../../../translations/en-GB/egui.ftl"),
    ),
    ("es", include_str!("../../../../translations/es/egui.ftl")),
    ("fr", include_str!("../../../../translations/fr/egui.ftl")),
    ("ja", include_str!("../../../../translations/ja/egui.ftl")),
    ("ko", include_str!("../../../../translations/ko/egui.ftl")),
    (
        "pt-BR",
        include_str!("../../../../translations/pt-BR/egui.ftl"),
    ),
    ("ru", include_str!("../../../../translations/ru/egui.ftl")),
    ("uk", include_str!("../../../../translations/uk/egui.ftl")),
    (
        "zh-CN",
        include_str!("../../../../translations/zh-CN/egui.ftl"),
    ),
    (
        "zh-TW",
        include_str!("../../../../translations/zh-TW/egui.ftl"),
    ),
];

pub(super) struct Localizer {
    english: Bundle,
    translated: Option<Bundle>,
}

impl Localizer {
    pub(super) fn new(locale: &str) -> Result<Self> {
        let mut localizer = Self {
            english: load("en", ENGLISH)?,
            translated: None,
        };
        localizer.set_locale(locale)?;
        Ok(localizer)
    }

    pub(super) fn set_locale(&mut self, locale: &str) -> Result<()> {
        self.translated = CATALOGS
            .iter()
            .find(|(id, _)| *id == locale)
            .map(|(id, source)| load(id, source))
            .transpose()?;
        Ok(())
    }

    pub(super) fn text<'a>(&'a self, id: &'a str) -> Cow<'a, str> {
        self.translate(id, None).unwrap_or(Cow::Borrowed(id))
    }

    pub(super) fn description(&self, id: &str) -> Cow<'_, str> {
        self.translate(id, Some("description")).unwrap_or_default()
    }

    pub(super) fn english(&self, id: &str, attr: Option<&str>) -> Cow<'_, str> {
        format(&self.english, id, attr).unwrap_or_default()
    }

    fn translate(&self, id: &str, attr: Option<&str>) -> Option<Cow<'_, str>> {
        self.translated
            .as_ref()
            .and_then(|bundle| format(bundle, id, attr))
            .or_else(|| format(&self.english, id, attr))
    }
}

fn load(locale: &str, source: &str) -> Result<Bundle> {
    let id = locale
        .parse()
        .with_context(|| format!("Fluent locale {locale}"))?;
    let resource = FluentResource::try_new(source.to_owned())
        .map_err(|(_, errors)| anyhow!("Invalid Fluent catalog {locale}: {errors:?}"))?;
    let mut bundle = FluentBundle::new(vec![id]);
    bundle
        .add_resource(resource)
        .map_err(|errors| anyhow!("Cannot register Fluent catalog {locale}: {errors:?}"))?;
    Ok(bundle)
}

fn format<'a>(bundle: &'a Bundle, id: &str, attr: Option<&str>) -> Option<Cow<'a, str>> {
    let message = bundle.get_message(id)?;
    let pattern = if let Some(attr) = attr {
        message.get_attribute(attr)?.value()
    } else {
        message.value()?
    };
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, None, &mut errors);
    errors.is_empty().then_some(value)
}

#[cfg(test)]
mod tests;
