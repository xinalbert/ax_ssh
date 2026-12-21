use super::*;
use axssh_config::config::UiLanguage;

#[test]
fn every_registered_locale_formats_the_settings_catalog() {
    let english = load("en", ENGLISH).unwrap();
    let mut locales: Vec<_> = CATALOGS.iter().map(|(locale, _)| *locale).collect();
    locales.push("en");
    locales.sort_unstable();
    let mut registered: Vec<_> = UiLanguage::bundled().map(UiLanguage::as_setting).collect();
    registered.sort_unstable();
    assert_eq!(locales, registered);

    let message_ids: Vec<_> = ENGLISH
        .lines()
        .filter_map(|line| line.split_once(" = ").map(|(id, _)| id))
        .filter(|id| !id.starts_with(char::is_whitespace))
        .collect();
    for (locale, source) in CATALOGS.iter().copied().chain([("en", ENGLISH)]) {
        let bundle = load(locale, source).unwrap();
        for &id in &message_ids {
            assert!(format(&bundle, id, None).is_some(), "{locale}: {id}");
            for attr in english.get_message(id).unwrap().attributes() {
                assert!(
                    format(&bundle, id, Some(attr.id())).is_some(),
                    "{locale}: {id}.{}",
                    attr.id()
                );
            }
        }
    }
}

#[test]
fn missing_or_unformattable_messages_use_the_english_value() {
    let mut locale = Localizer::new("en").unwrap();
    locale.translated = Some(
        load(
            "es",
            "settings = Ajustes\nsettings-language = { $missing }\n",
        )
        .unwrap(),
    );
    assert_eq!(locale.text("settings"), "Ajustes");
    assert_eq!(locale.text("settings-language"), "Language");
    assert_eq!(
        locale.description("settings-language"),
        "Language used by the AxSSH interface"
    );
    locale.set_locale("en").unwrap();
    assert_eq!(locale.text("settings"), "Settings");
}

#[test]
fn bundled_fonts_cover_catalogs_and_language_names() {
    use eframe::egui::{Context, FontFamily, FontId};

    let ctx = Context::default();
    super::super::configure_fonts(&ctx);
    let mut output = ctx.run_ui(Default::default(), |_| {
        ctx.fonts_mut(|fonts| {
            for family in [
                FontFamily::Proportional,
                FontFamily::Name("AxSSH bold".into()),
            ] {
                let font = FontId::new(14.0, family);
                for (locale, source) in CATALOGS.iter().copied().chain([("en", ENGLISH)]) {
                    let language = UiLanguage::from_setting(locale);
                    for ch in source.chars().chain(language.native_name().chars()) {
                        // has_glyph can reject characters in the replacement glyph's own face.
                        assert!(
                            ch.is_whitespace() || fonts.glyph_width(&font, ch) > 0.0,
                            "{locale}: missing glyph {ch:?} in {font:?}"
                        );
                    }
                }
            }
        });
    });
    output.textures_delta.clear();
}
