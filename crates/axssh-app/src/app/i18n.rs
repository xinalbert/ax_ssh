//! Bundled egui interface messages. The config crate owns locale selection.

use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, anyhow};
use eframe::egui;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};

type Bundle = fluent_bundle::concurrent::FluentBundle<FluentResource>;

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
    translated: Option<Bundle>,
}

impl Localizer {
    pub(super) fn new(locale: &str) -> Result<Self> {
        english_bundle()
            .as_ref()
            .map_err(|error| anyhow!("{error:#}"))?;
        let translated = CATALOGS
            .iter()
            .find(|(id, _)| *id == locale)
            .map(|(id, source)| load(id, source))
            .transpose()?;
        Ok(Self { translated })
    }

    pub(super) fn install(self: &Arc<Self>, ctx: &egui::Context) {
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("axssh-interface-language"),
                Arc::clone(self),
            )
        });
    }

    pub(super) fn current(ctx: &egui::Context) -> Arc<Self> {
        ctx.data(|data| data.get_temp(egui::Id::unique("axssh-interface-language")))
            .unwrap_or_else(|| {
                static DEFAULT: OnceLock<Arc<Localizer>> = OnceLock::new();
                Arc::clone(DEFAULT.get_or_init(|| Arc::new(Self { translated: None })))
            })
    }

    pub(super) fn text<'a>(&'a self, id: &'a str) -> Cow<'a, str> {
        self.translate(id, None, None).unwrap_or(Cow::Borrowed(id))
    }

    pub(super) fn with<'a>(
        &'a self,
        id: &'a str,
        values: impl IntoIterator<Item = (&'static str, FluentValue<'a>)>,
    ) -> Cow<'a, str> {
        let mut args = FluentArgs::new();
        for (name, value) in values {
            args.set(name, value);
        }
        self.translate(id, None, Some(&args))
            .unwrap_or(Cow::Borrowed(id))
    }

    pub(super) fn description(&self, id: &str) -> Cow<'_, str> {
        self.translate(id, Some("description"), None)
            .unwrap_or_default()
    }

    pub(super) fn english(&self, id: &str, attr: Option<&str>) -> Cow<'_, str> {
        english_bundle()
            .as_ref()
            .ok()
            .and_then(|bundle| format(bundle, id, attr, None))
            .unwrap_or_default()
    }

    fn translate(
        &self,
        id: &str,
        attr: Option<&str>,
        args: Option<&FluentArgs<'_>>,
    ) -> Option<Cow<'_, str>> {
        self.translated
            .as_ref()
            .and_then(|bundle| format(bundle, id, attr, args))
            .or_else(|| format(english_bundle().as_ref().ok()?, id, attr, args))
    }
}

fn english_bundle() -> &'static Result<Bundle> {
    static ENGLISH_BUNDLE: OnceLock<Result<Bundle>> = OnceLock::new();
    ENGLISH_BUNDLE.get_or_init(|| load("en", ENGLISH))
}

fn load(locale: &str, source: &str) -> Result<Bundle> {
    let id = locale
        .parse()
        .with_context(|| format!("Fluent locale {locale}"))?;
    let resource = FluentResource::try_new(source.to_owned())
        .map_err(|(_, errors)| anyhow!("Invalid Fluent catalog {locale}: {errors:?}"))?;
    let mut bundle = Bundle::new_concurrent(vec![id]);
    // All bundled languages are left-to-right. Avoid inserting isolate marks
    // into accessibility labels and quoted paths.
    bundle.set_use_isolating(false);
    bundle
        .add_resource(resource)
        .map_err(|errors| anyhow!("Cannot register Fluent catalog {locale}: {errors:?}"))?;
    Ok(bundle)
}

fn format<'a>(
    bundle: &'a Bundle,
    id: &str,
    attr: Option<&str>,
    args: Option<&FluentArgs<'_>>,
) -> Option<Cow<'a, str>> {
    let message = bundle.get_message(id)?;
    let pattern = if let Some(attr) = attr {
        message.get_attribute(attr)?.value()
    } else {
        message.value()?
    };
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, args, &mut errors);
    errors.is_empty().then_some(value)
}

#[cfg(test)]
mod tests;
