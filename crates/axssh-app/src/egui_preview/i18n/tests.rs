use super::*;
use axssh_config::config::UiLanguage;

#[test]
fn every_registered_locale_formats_the_full_catalog() {
    let english = load("en", ENGLISH).unwrap();
    let mut locales: Vec<_> = CATALOGS.iter().map(|(locale, _)| *locale).collect();
    locales.push("en");
    locales.sort_unstable();
    let mut registered: Vec<_> = UiLanguage::bundled().map(UiLanguage::as_setting).collect();
    registered.sort_unstable();
    assert_eq!(locales, registered);

    let message_ids: Vec<_> = ENGLISH
        .lines()
        .filter_map(|line| line.split_once(" =").map(|(id, _)| id))
        .filter(|id| !id.starts_with(char::is_whitespace))
        .collect();
    let args: FluentArgs<'_> = [
        ("name", FluentValue::from("AxSSH")),
        ("number", "3".into()),
        ("title", "Shell".into()),
        ("count", 2.into()),
        ("selected", 1.into()),
        ("path", "/tmp/test".into()),
        ("reason", "Unavailable".into()),
        ("ms", 42.into()),
        ("updated", "15:30:10".into()),
        ("code", "7".into()),
        ("seconds", 4.into()),
        ("attempt", 2.into()),
        ("limit", 5.into()),
    ]
    .into_iter()
    .collect();
    for (locale, source) in CATALOGS.iter().copied().chain([("en", ENGLISH)]) {
        let bundle = load(locale, source).unwrap();
        for &id in &message_ids {
            assert!(
                format(&bundle, id, None, Some(&args)).is_some(),
                "{locale}: {id}"
            );
            for attr in english.get_message(id).unwrap().attributes() {
                assert!(
                    format(&bundle, id, Some(attr.id()), Some(&args)).is_some(),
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
    let locale = Localizer::new("en").unwrap();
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

#[test]
fn language_switch_replaces_workspace_messages_and_preserves_user_values() {
    let ctx = egui::Context::default();
    Arc::new(Localizer::new("en").unwrap()).install(&ctx);
    let en = Localizer::current(&ctx);
    assert_eq!(en.text("menu-file"), "File");
    assert_eq!(
        en.with("sftp-dropped-upload-title", [("count", 1.into())]),
        "Upload 1 dropped item",
    );
    assert_eq!(
        en.with(
            "sftp-items-selected",
            [("count", 2.into()), ("selected", 1.into())]
        ),
        "2 items · 1 selected",
    );

    Arc::new(Localizer::new("zh-CN").unwrap()).install(&ctx);
    let zh = Localizer::current(&ctx);
    assert_eq!(zh.text("menu-file"), "文件");
    assert_eq!(zh.text("sftp-local-files"), "本地文件");
    let path = "/srv/{raw}/résumé.txt";
    assert_eq!(
        zh.with("transfer-conflict-title", [("path", path.into())]),
        format!("目标已存在：{path}"),
    );
    assert_eq!(en.text("menu-file"), "File");
}
