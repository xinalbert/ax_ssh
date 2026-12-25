use std::sync::Arc;

use eframe::egui::{self, FontData, FontFamily};

use super::{TERMINAL_BOLD_FONT, TERMINAL_EMOJI_FONT, TERMINAL_FONT};

pub(super) fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let terminal_defaults = fonts
        .families
        .get(&FontFamily::Monospace)
        .cloned()
        .unwrap_or_default();
    let faces = [
        (
            "AxSSH regular",
            include_bytes!("../../../../assets/fonts/JetBrainsMono-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH bold",
            include_bytes!("../../../../assets/fonts/JetBrainsMono-Bold.ttf").as_slice(),
        ),
        (
            "AxSSH CJK",
            include_bytes!("../../../../assets/fonts/MapleMono-NF-CN-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH Hangul fallback",
            include_bytes!("../../../../assets/fonts/AxSSH-HangulFallback-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH Nerd fallback",
            include_bytes!("../../../../assets/fonts/AxSSH-NerdFontFallback-Regular.ttf")
                .as_slice(),
        ),
        (
            "AxSSH terminal symbols",
            include_bytes!("../../../../assets/fonts/AxSSH-TerminalSymbols-Regular.ttf").as_slice(),
        ),
        (
            "AxSSH Han fallback",
            include_bytes!("../../../../assets/fonts/AxSSH-HanFallback-Regular.otf").as_slice(),
        ),
    ];
    macro_rules! noto_face {
        ($face:literal) => {
            (
                $face,
                include_bytes!(concat!(
                    "../../../../assets/fonts/AxSSH-",
                    $face,
                    "Fallback-Regular.ttf"
                ))
                .as_slice(),
            )
        };
    }
    let fallback_faces = [
        noto_face!("SansHebrew"),
        noto_face!("SansArabic"),
        noto_face!("SansSyriac"),
        noto_face!("SansThaana"),
        noto_face!("SansDevanagari"),
        noto_face!("SansBengali"),
        noto_face!("SansGurmukhi"),
        noto_face!("SansGujarati"),
        noto_face!("SansOriya"),
        noto_face!("SansTamil"),
        noto_face!("SansTelugu"),
        noto_face!("SansKannada"),
        noto_face!("SansMalayalam"),
        noto_face!("SansSinhala"),
        noto_face!("SansThai"),
        noto_face!("SansLao"),
        noto_face!("SerifTibetan"),
        noto_face!("SansMyanmar"),
        noto_face!("SansKhmer"),
        noto_face!("SansCoptic"),
        noto_face!("SansGothic"),
        noto_face!("Music"),
    ];
    for (name, bytes) in faces.into_iter().chain(fallback_faces) {
        fonts
            .font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    }
    for family in [
        FontFamily::Proportional,
        FontFamily::Monospace,
        FontFamily::Name("AxSSH bold".into()),
    ] {
        let primary = if family == FontFamily::Name("AxSSH bold".into()) {
            "AxSSH bold"
        } else {
            "AxSSH regular"
        };
        let stack = fonts.families.entry(family).or_default();
        stack.splice(
            ..0,
            [
                primary.into(),
                "AxSSH CJK".into(),
                "AxSSH Hangul fallback".into(),
                "AxSSH Nerd fallback".into(),
            ],
        );
    }
    let emoji = FontData::from_static(include_bytes!(
        "../../../../assets/fonts/NotoEmoji-Variable.ttf"
    ))
    .tweak(egui::FontTweak {
        scale: 0.9,
        ..Default::default()
    });
    fonts
        .font_data
        .insert(TERMINAL_EMOJI_FONT.into(), Arc::new(emoji));
    for (family, primary) in [
        (TERMINAL_FONT, "AxSSH regular"),
        (TERMINAL_BOLD_FONT, "AxSSH bold"),
        (TERMINAL_EMOJI_FONT, TERMINAL_EMOJI_FONT),
    ] {
        let mut stack = vec![primary.to_owned()];
        if family == TERMINAL_EMOJI_FONT {
            stack.push("AxSSH regular".into());
        }
        stack.extend(
            [
                "AxSSH terminal symbols",
                "AxSSH CJK",
                "AxSSH Hangul fallback",
                "AxSSH Nerd fallback",
                "AxSSH Han fallback",
            ]
            .map(str::to_owned),
        );
        stack.extend(fallback_faces.iter().map(|(name, _)| (*name).to_owned()));
        if family != TERMINAL_EMOJI_FONT {
            stack.push(TERMINAL_EMOJI_FONT.into());
        }
        stack.extend(terminal_defaults.iter().cloned());
        fonts
            .families
            .insert(FontFamily::Name(family.into()), stack);
    }
    ctx.set_fonts(fonts);
}
