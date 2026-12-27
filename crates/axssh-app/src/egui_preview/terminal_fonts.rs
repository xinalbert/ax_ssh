use std::sync::Arc;

use eframe::egui::{self, FontData, FontFamily, FontId, epaint::text::VariationCoords};

use super::{TERMINAL_BOLD_FONT, TERMINAL_EMOJI_FONT, TERMINAL_FONT};

const UI_EMPHASIS: &str = "AxSSH UI emphasis";

pub(super) fn ui_font(size: f32, emphasis: bool) -> FontId {
    if emphasis {
        FontId::new(size, FontFamily::Name(UI_EMPHASIS.into()))
    } else {
        FontId::proportional(size)
    }
}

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
    let monospace = fonts.families.entry(FontFamily::Monospace).or_default();
    monospace.splice(
        ..0,
        [
            "AxSSH regular",
            "AxSSH CJK",
            "AxSSH Hangul fallback",
            "AxSSH Nerd fallback",
        ]
        .map(str::to_owned),
    );
    let ui_defaults = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let ui_face =
        FontData::from_static(include_bytes!("../../../../assets/fonts/InterVariable.ttf"));
    for (family, name, weight) in [
        (FontFamily::Proportional, "AxSSH UI", 400.0),
        (FontFamily::Name(UI_EMPHASIS.into()), UI_EMPHASIS, 600.0),
    ] {
        let face = ui_face.clone().tweak(egui::FontTweak {
            coords: VariationCoords::new([(b"wght", weight)]),
            ..Default::default()
        });
        fonts.font_data.insert(name.into(), Arc::new(face));
        let mut stack = [
            name,
            "AxSSH CJK",
            "AxSSH Hangul fallback",
            "AxSSH Han fallback",
        ]
        .map(str::to_owned)
        .to_vec();
        stack.extend(fallback_faces.iter().map(|(name, _)| (*name).to_owned()));
        stack.push("AxSSH Nerd fallback".into());
        stack.extend(ui_defaults.iter().cloned());
        fonts.families.insert(family, stack);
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
