use super::*;

fn check_replies(model: &mut TerminalModel, sequence: &[u8], expected: &[&[u8]]) {
    assert_eq!(
        model.process_with_responses(sequence),
        expected,
        "{sequence:?}"
    );
}

#[test]
fn keyboard_negotiation_tracks_live_flags_and_separate_screens() {
    let mut model = TerminalModel::new(80, 24, 10);
    let mut other = TerminalModel::new(80, 24, 10);
    check_replies(
        &mut model,
        b"\x1b[?u\x1b[=1u\x1b[=6;2u\x1b[=2;3u\x1b[?u",
        &[b"\x1b[?0u", b"\x1b[?5u"],
    );
    check_replies(&mut model, b"\x1b[>8u\x1b[=16;2u\x1b[?u", &[b"\x1b[?24u"]);
    check_replies(
        &mut model,
        b"\x1b[?1049h\x1b[?u\x1b[=2u\x1b[>4u\x1b[?u",
        &[b"\x1b[?0u", b"\x1b[?4u"],
    );
    check_replies(
        &mut model,
        b"\x1b[?1049l\x1b[?u\x1b[<u\x1b[?u",
        &[b"\x1b[?24u", b"\x1b[?5u"],
    );
    check_replies(
        &mut model,
        b"\x1b[?47h\x1b[<u\x1b[?u\x1bc\x1b[?u\x1b[?47h\x1b[?u",
        &[b"\x1b[?2u", b"\x1b[?0u", b"\x1b[?0u"],
    );
    check_replies(&mut other, b"\x1b[?u", &[b"\x1b[?0u"]);
}

#[test]
fn keyboard_stack_evicts_oldest_without_mutating_titles() {
    let mut model = TerminalModel::new(80, 24, 10);
    model.process(b"\x1b]2;saved\x07\x1b[22t\x1b]2;active\x07\x1b[=1u");
    let _ = model.take_title_update();
    model.process(&b"\x1b[>2u".repeat(4097));
    check_replies(
        &mut model,
        b"\x1b[?u\x1b[<4095u\x1b[?u\x1b[<65535u\x1b[?u",
        &[b"\x1b[?2u", b"\x1b[?2u", b"\x1b[?0u"],
    );
    model.process(b"\x1b[23t");
    assert_eq!(model.take_title_update(), Some(Some("saved".to_owned())));

    let mut untitled = TerminalModel::new(80, 24, 10);
    untitled.process(&b"\x1b[>1u".repeat(4097));
    check_replies(&mut untitled, b"\x1b[?u", &[b"\x1b[?1u"]);
}

fn event(key: &TerminalKey) -> TerminalKeyEvent<'_> {
    TerminalKeyEvent {
        key: Some(key),
        phase: TerminalKeyPhase::Press,
        modifiers: TerminalModifiers::default(),
        unshifted: None,
        shifted: None,
        base_layout: None,
        functional_code: None,
        modifier_key: false,
        text: "",
    }
}

#[test]
fn keyboard_enhancements_encode_key_events_and_commit_without_duplicates() {
    let mut model = TerminalModel::new(80, 24, 10);
    let key = TerminalKey::Text("É".to_owned());
    let mut typed = TerminalKeyEvent {
        unshifted: Some('é'),
        shifted: Some('É'),
        base_layout: Some('e'),
        modifiers: TerminalModifiers {
            shift: true,
            ..Default::default()
        },
        text: "É",
        ..event(&key)
    };
    assert_eq!(model.encode_extended_key(&typed), None);
    model.process(b"\x1b[=1u");
    assert_eq!(
        model
            .encode_extended_key(&event(&TerminalKey::Escape))
            .as_deref(),
        Some(b"\x1b[27u".as_slice())
    );
    assert_eq!(model.encode_extended_key(&typed), None);
    model.process(b"\x1b[=8u");
    assert_eq!(
        model.encode_extended_key(&typed).as_deref(),
        Some(b"\x1b[233;2u".as_slice())
    );
    model.process(b"\x1b[=31u");
    assert_eq!(
        model.encode_extended_key(&typed).as_deref(),
        Some(b"\x1b[233:201:101;2;201u".as_slice())
    );
    typed.phase = TerminalKeyPhase::Repeat;
    assert_eq!(
        model.encode_extended_key(&typed).as_deref(),
        Some(b"\x1b[233:201:101;2:2;201u".as_slice())
    );
    typed.phase = TerminalKeyPhase::Release;
    assert_eq!(
        model.encode_extended_key(&typed).as_deref(),
        Some(b"\x1b[233:201:101;2:3u".as_slice())
    );
    assert_eq!(
        model.encode_text_commit("你好").as_deref(),
        Some(b"\x1b[0;1;20320:22909u".as_slice())
    );

    let keypad = TerminalKeyEvent {
        functional_code: Some(57419),
        ..event(&TerminalKey::Up)
    };
    assert_eq!(
        model.encode_extended_key(&keypad).as_deref(),
        Some(b"\x1b[57419u".as_slice())
    );
    let shift = TerminalKeyEvent {
        key: None,
        functional_code: Some(57441),
        modifier_key: true,
        phase: TerminalKeyPhase::Release,
        ..event(&TerminalKey::Escape)
    };
    assert_eq!(
        model.encode_extended_key(&shift).as_deref(),
        Some(b"\x1b[57441;1:3u".as_slice())
    );
    model.process(b"\x1b[=2u");
    let navigation = TerminalKeyEvent {
        phase: TerminalKeyPhase::Release,
        ..event(&TerminalKey::Up)
    };
    assert_eq!(
        model.encode_extended_key(&navigation).as_deref(),
        Some(b"\x1b[1;1:3A".as_slice())
    );
    let enter = TerminalKeyEvent {
        phase: TerminalKeyPhase::Release,
        ..event(&TerminalKey::Return)
    };
    assert_eq!(model.encode_extended_key(&enter), None);
    assert_eq!(model.encode_text_commit("你好"), None);
    model.process(b"\x1b[?2l");
    assert_eq!(model.encode_extended_key(&navigation), None);
}

#[test]
fn keyboard_xterm_modify_other_keys_yields_to_kitty_until_pop() {
    let mut model = TerminalModel::new(80, 24, 10);
    let key = TerminalKey::Text("c".into());
    let mut modified = event(&key);
    modified.modifiers.control = true;
    assert_eq!(
        model.encode_input_key(&key, modified.modifiers).as_deref(),
        Some(b"\x03".as_slice())
    );
    check_replies(
        &mut model,
        b"\x1b[?4m\x1b[>4;1m\x1b[?4m",
        &[b"\x1b[>4;0m", b"\x1b[>4;1m"],
    );
    assert_eq!(model.encode_extended_key(&modified), None);
    modified.modifiers.shift = true;
    modified.shifted = Some('C');
    assert_eq!(
        model.encode_extended_key(&modified).as_deref(),
        Some(b"\x1b[27;6;67~".as_slice())
    );
    modified.modifiers.shift = false;
    modified.modifiers.alt = true;
    assert_eq!(
        model.encode_extended_key(&modified).as_deref(),
        Some(b"\x1b[27;7;99~".as_slice())
    );
    modified.modifiers.alt = false;
    check_replies(&mut model, b"\x1b[>4;2m\x1b[?4m", &[b"\x1b[>4;2m"]);
    assert_eq!(
        model.encode_extended_key(&modified).as_deref(),
        Some(b"\x1b[27;5;99~".as_slice())
    );
    model.process(b"\x1b[>1u");
    assert_eq!(
        model.encode_extended_key(&modified).as_deref(),
        Some(b"\x1b[99;5u".as_slice())
    );
    model.process(b"\x1b[<u");
    assert_eq!(
        model.encode_extended_key(&modified).as_deref(),
        Some(b"\x1b[27;5;99~".as_slice())
    );
    check_replies(&mut model, b"\x1bc\x1b[?4m", &[b"\x1b[>4;0m"]);
    assert_eq!(model.encode_extended_key(&modified), None);
}
