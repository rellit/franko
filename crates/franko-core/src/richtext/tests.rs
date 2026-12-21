use super::*;

fn bold() -> Style {
    Style {
        bold: true,
        ..Style::default()
    }
}

fn runs(e: &Editor, b: usize) -> Vec<(String, Style)> {
    match &e.doc().blocks[b].content {
        Content::Text { runs, .. } => runs
            .iter()
            .map(|r| (r.text.clone(), r.style.clone()))
            .collect(),
        _ => Vec::new(),
    }
}

fn kind(e: &Editor, b: usize) -> Option<Kind> {
    match &e.doc().blocks[b].content {
        Content::Text { kind, .. } => Some(*kind),
        _ => None,
    }
}

fn texts(e: &Editor) -> Vec<String> {
    (0..e.doc().blocks.len()).map(|b| e.doc().text(b)).collect()
}

fn editor(lines: &[&str]) -> Editor {
    Editor::new(Document::from_plain(&lines.join("\n")))
}

#[test]
fn typing_keeps_the_style_left_of_the_cursor() {
    let mut e = Editor::new(Document::new(vec![Block::text(
        Kind::Paragraph,
        vec![
            Run::new("Hallo ", Style::default()),
            Run::new("Welt", bold()),
        ],
    )]));
    e.move_to(Pos::new(0, 8), false);
    e.type_text("X");
    assert_eq!(e.doc().text(0), "Hallo WeXlt");
    assert_eq!(runs(&e, 0)[1], ("WeXlt".to_owned(), bold()));
    // Am Blockanfang zählt der erste Lauf.
    e.move_to(Pos::new(0, 0), false);
    e.type_text("Y");
    assert_eq!(runs(&e, 0)[0].1, Style::default());
}

#[test]
fn typing_is_undone_word_by_word() {
    let mut e = editor(&[""]);
    e.type_text("Hallo");
    e.type_text(" ");
    e.type_text("W");
    e.type_text("elt");
    assert_eq!(e.doc().text(0), "Hallo Welt");
    assert!(e.undo());
    assert_eq!(e.doc().text(0), "Hallo ");
    assert!(e.undo());
    assert_eq!(e.doc().text(0), "");
    assert!(!e.undo(), "nichts mehr rückgängig zu machen");
    assert!(e.redo());
    assert!(e.redo());
    assert_eq!(e.doc().text(0), "Hallo Welt");
    assert_eq!(e.head(), Pos::new(0, 11 - 1));
}

#[test]
fn enter_splits_and_ends_lists() {
    let mut e = Editor::new(Document::new(vec![Block::text(
        Kind::Bullet,
        vec![Run::new("Brot und Milch", Style::default())],
    )]));
    e.move_to(Pos::new(0, 4), false);
    e.enter();
    assert_eq!(texts(&e), ["Brot", " und Milch"]);
    assert_eq!(kind(&e, 1), Some(Kind::Bullet), "neuer Listenpunkt");
    assert_eq!(e.head(), Pos::new(1, 0));
    // Leerer Listenpunkt: Enter beendet die Liste.
    e.move_to(Pos::new(1, e.doc().len(1)), false);
    e.enter();
    assert_eq!(kind(&e, 2), Some(Kind::Bullet));
    e.enter();
    assert_eq!(kind(&e, 2), Some(Kind::Paragraph));
    assert_eq!(e.doc().blocks.len(), 3);
}

#[test]
fn enter_after_a_heading_gives_a_paragraph() {
    let mut e = Editor::new(Document::new(vec![Block::text(
        Kind::Heading,
        vec![Run::new("Titel", Style::default())],
    )]));
    e.move_to(Pos::new(0, 5), false);
    e.enter();
    assert_eq!(kind(&e, 1), Some(Kind::Paragraph));
}

#[test]
fn backspace_at_the_start_lifts_the_list_then_joins() {
    let mut e = Editor::new(Document::new(vec![
        Block::paragraph("Eins"),
        Block::text(Kind::Bullet, vec![Run::new("Zwei", Style::default())]),
    ]));
    e.move_to(Pos::new(1, 0), false);
    e.backspace();
    assert_eq!(kind(&e, 1), Some(Kind::Paragraph));
    e.backspace();
    assert_eq!(texts(&e), ["EinsZwei"]);
    assert_eq!(e.head(), Pos::new(0, 4));
}

#[test]
fn backspace_and_delete_remove_whole_graphemes() {
    let mut e = editor(&["a👍🏽e\u{301}"]);
    e.move_to(Pos::new(0, e.doc().len(0)), false);
    e.backspace();
    assert_eq!(e.doc().text(0), "a👍🏽");
    e.backspace();
    assert_eq!(e.doc().text(0), "a");
    let mut e = editor(&["👍🏽x"]);
    e.move_to(Pos::new(0, 0), false);
    e.delete();
    assert_eq!(e.doc().text(0), "x");
}

#[test]
fn deleting_a_selection_across_blocks_joins_them() {
    let mut e = editor(&["Erste Zeile", "Mitte", "Letzte Zeile"]);
    e.move_to(Pos::new(0, 5), false);
    e.move_to(Pos::new(2, 6), true);
    assert_eq!(e.selected_text(), " Zeile\nMitte\nLetzte");
    e.backspace();
    assert_eq!(texts(&e), ["Erste Zeile"]);
    assert_eq!(e.head(), Pos::new(0, 5));
    assert!(e.undo());
    assert_eq!(texts(&e), ["Erste Zeile", "Mitte", "Letzte Zeile"]);
    assert_eq!(e.selection(), (Pos::new(0, 5), Pos::new(2, 6)));
}

#[test]
fn typing_replaces_the_selection() {
    let mut e = editor(&["Hallo Welt"]);
    e.move_to(Pos::new(0, 6), false);
    e.move_to(Pos::new(0, 10), true);
    e.type_text("Anna");
    assert_eq!(e.doc().text(0), "Hallo Anna");
}

#[test]
fn bold_on_a_selection_and_off_again() {
    let mut e = editor(&["Hallo Welt", "zweite Zeile"]);
    e.move_to(Pos::new(0, 6), false);
    e.move_to(Pos::new(1, 6), true);
    e.toggle(Mark::Bold);
    assert_eq!(
        runs(&e, 0),
        [
            ("Hallo ".to_owned(), Style::default()),
            ("Welt".to_owned(), bold())
        ]
    );
    assert_eq!(
        runs(&e, 1),
        [
            ("zweite".to_owned(), bold()),
            (" Zeile".to_owned(), Style::default())
        ]
    );
    assert!(e.marks().bold, "Leiste zeigt fett");
    e.toggle(Mark::Bold);
    assert_eq!(runs(&e, 0), [("Hallo Welt".to_owned(), Style::default())]);
    // Teilweise fett: erst alles fett.
    e.move_to(Pos::new(0, 0), false);
    e.move_to(Pos::new(0, 5), true);
    e.toggle(Mark::Bold);
    e.move_to(Pos::new(0, 0), false);
    e.move_to(Pos::new(0, 10), true);
    assert!(!e.marks().bold);
    e.toggle(Mark::Bold);
    assert_eq!(runs(&e, 0), [("Hallo Welt".to_owned(), bold())]);
}

#[test]
fn bold_without_selection_applies_to_the_next_typing() {
    let mut e = editor(&["Hallo "]);
    e.move_to(Pos::new(0, 6), false);
    e.toggle(Mark::Bold);
    assert!(e.marks().bold);
    e.type_text("Welt");
    assert_eq!(runs(&e, 0)[1], ("Welt".to_owned(), bold()));
    // Bewegen vergisst den vorgemerkten Stil.
    e.toggle(Mark::Italic);
    e.move_to(Pos::new(0, 0), false);
    assert!(!e.marks().italic);
}

#[test]
fn link_on_a_selection() {
    let mut e = editor(&["Siehe Entwurf hier"]);
    e.move_to(Pos::new(0, 6), false);
    e.move_to(Pos::new(0, 13), true);
    e.set_link(Some("https://example.org/a".into()));
    assert_eq!(
        runs(&e, 0)[1].1.link.as_deref(),
        Some("https://example.org/a")
    );
    assert_eq!(
        e.link_at(Pos::new(0, 8)).as_deref(),
        Some("https://example.org/a")
    );
    e.set_link(None);
    assert_eq!(runs(&e, 0).len(), 1);
}

#[test]
fn list_kind_toggles_for_all_selected_blocks() {
    let mut e = editor(&["Brot", "Milch", "Rest"]);
    e.move_to(Pos::new(0, 1), false);
    e.move_to(Pos::new(1, 1), true);
    e.toggle_kind(Kind::Bullet);
    assert_eq!(kind(&e, 0), Some(Kind::Bullet));
    assert_eq!(kind(&e, 1), Some(Kind::Bullet));
    assert_eq!(kind(&e, 2), Some(Kind::Paragraph));
    assert_eq!(e.kind_at(), Some(Kind::Bullet));
    e.toggle_kind(Kind::Bullet);
    assert_eq!(kind(&e, 0), Some(Kind::Paragraph));
}

#[test]
fn indent_gives_a_second_list_level() {
    let mut e = Editor::new(Document::new(vec![
        Block::text(Kind::Bullet, vec![Run::new("Eins", Style::default())]),
        Block::text(Kind::Bullet, vec![Run::new("Zwei", Style::default())]),
    ]));
    e.move_to(Pos::new(1, 0), false);
    assert!(e.indent(true));
    assert_eq!(e.doc().blocks[1].level(), 1);
    assert!(!e.indent(true), "höchstens zwei Ebenen");
    assert!(e.indent(false));
    assert_eq!(e.doc().blocks[1].level(), 0);
    let mut p = editor(&["Absatz"]);
    assert!(
        !p.indent(true),
        "Absätze rücken nicht ein (Tab geht weiter)"
    );
}

#[test]
fn image_splits_the_block_and_is_selected() {
    let mut e = editor(&["Vorher Nachher"]);
    e.move_to(Pos::new(0, 7), false);
    e.insert_image(3, (800, 600), 400);
    assert_eq!(texts(&e)[0], "Vorher ");
    assert!(e.doc().is_image(1));
    assert_eq!(texts(&e)[2], "Nachher");
    assert_eq!(e.selection(), (Pos::new(1, 0), Pos::new(1, 1)));
    // Ziehen am Griff: ein Schritt fürs Rückgängigmachen.
    e.resize_image(1, 450, true);
    e.resize_image(1, 500, false);
    e.resize_image(1, 520, false);
    assert_eq!(e.doc().image_width(1), Some(520));
    assert!(e.undo());
    assert_eq!(e.doc().image_width(1), Some(400));
    // Ausgewähltes Bild löschen: kein leerer Absatz bleibt zurück.
    e.move_to(Pos::new(1, 0), false);
    e.move_to(Pos::new(1, 1), true);
    e.backspace();
    assert_eq!(texts(&e), ["Vorher ", "Nachher"]);
}

#[test]
fn backspace_after_an_image_removes_it() {
    let mut e = editor(&["Text"]);
    e.move_to(Pos::new(0, 0), false);
    e.insert_image(1, (10, 10), 10);
    e.move_to(Pos::new(1, 0), false);
    e.backspace();
    assert_eq!(texts(&e), ["Text"]);
}

#[test]
fn pasting_lines_makes_blocks_in_one_step() {
    let mut e = editor(&["Anfang Ende"]);
    e.move_to(Pos::new(0, 7), false);
    e.insert("eins\nzwei\ndrei ");
    assert_eq!(texts(&e), ["Anfang eins", "zwei", "drei Ende"]);
    assert_eq!(e.head(), Pos::new(2, 5));
    assert!(e.undo());
    assert_eq!(texts(&e), ["Anfang Ende"]);
}

#[test]
fn markdown_shortcuts_while_typing() {
    for (typed, expected) in [
        ("- ", Kind::Bullet),
        ("* ", Kind::Bullet),
        ("1. ", Kind::Number),
        ("> ", Kind::Quote),
        ("# ", Kind::Heading),
    ] {
        let mut e = editor(&[""]);
        for c in typed.chars() {
            e.type_text(&c.to_string());
        }
        assert_eq!(kind(&e, 0), Some(expected), "{typed:?}");
        assert_eq!(e.doc().text(0), "");
        // Rückgängig holt die Zeichen zurück, nicht den ganzen Absatz.
        assert!(e.undo());
        assert_eq!(e.doc().text(0), typed, "{typed:?}");
        assert_eq!(kind(&e, 0), Some(Kind::Paragraph));
    }
    let mut e = editor(&[""]);
    for c in "Das ist **wichtig**".chars() {
        e.type_text(&c.to_string());
    }
    assert_eq!(
        runs(&e, 0),
        [
            ("Das ist ".to_owned(), Style::default()),
            ("wichtig".to_owned(), bold())
        ]
    );
    e.type_text(" ");
    assert_eq!(runs(&e, 0)[2].1, Style::default(), "danach wieder normal");
    let mut e = editor(&[""]);
    for c in "ein *Wort*".chars() {
        e.type_text(&c.to_string());
    }
    assert!(runs(&e, 0)[1].1.italic);
    // Mitten im Text keine Listen.
    let mut e = editor(&["a"]);
    e.move_to(Pos::new(0, 1), false);
    e.type_text("-");
    e.type_text(" ");
    assert_eq!(kind(&e, 0), Some(Kind::Paragraph));
}

#[test]
fn plain_text_round_trip() {
    let plain = "Hallo Anna,\n\n> Zitat eins\n> Zitat zwei\n\n- Punkt\n1. Erster\nGruß";
    let doc = Document::from_plain(plain);
    assert_eq!(doc.blocks.len(), 8);
    assert!(matches!(
        doc.blocks[2].content,
        Content::Text {
            kind: Kind::Quote,
            ..
        }
    ));
    assert_eq!(doc.text(2), "Zitat eins");
    assert_eq!(doc.to_plain(), plain);
}

#[test]
fn plain_text_of_images_and_originals() {
    let doc = Document::new(vec![
        Block::paragraph("Siehe Bild:"),
        Block::image(1, (10, 10), 10),
        Block::original("<p>Alt</p>".into(), "Alt\nZeile".into()),
    ]);
    assert_eq!(doc.to_plain(), "Siehe Bild:\n\n> Alt\n> Zeile");
}

#[test]
fn unchanged_blocks_keep_their_id() {
    let mut e = editor(&["eins", "zwei"]);
    let before: Vec<u64> = e.doc().blocks.iter().map(|b| b.id).collect();
    e.move_to(Pos::new(1, 4), false);
    e.type_text("!");
    let after: Vec<u64> = e.doc().blocks.iter().map(|b| b.id).collect();
    assert_eq!(before[0], after[0]);
    assert_ne!(before[1], after[1]);
}

#[test]
fn serializes_without_ids() {
    let doc = Document::new(vec![
        Block::text(Kind::Heading, vec![Run::new("Titel", bold())]),
        Block::image(4, (640, 480), 320),
    ]);
    let json = serde_json::to_string(&doc).unwrap();
    assert!(!json.contains("\"id\""));
    let back: Document = serde_json::from_str(&json).unwrap();
    assert_eq!(back, doc);
}

#[test]
fn signature_is_replaced_in_place() {
    let mut doc = Document::from_plain("Hallo,\n\nText");
    doc.blocks.push(Block::paragraph("-- ").signed());
    doc.blocks.push(Block::paragraph("Tim").signed());
    doc.blocks
        .push(Block::original("<p>x</p>".into(), "x".into()));
    let mut e = Editor::new(doc);
    assert_eq!(e.doc().signature_text().as_deref(), Some("-- \nTim"));
    e.replace_signature(vec![Block::paragraph("Gruß, T.").signed()]);
    assert_eq!(texts(&e), ["Hallo,", "", "Text", "Gruß, T.", ""]);
    assert!(e.doc().is_original(4));
    e.replace_signature(Vec::new());
    assert_eq!(e.doc().signature_text(), None);
    assert!(e.undo());
    assert_eq!(e.doc().signature_text().as_deref(), Some("Gruß, T."));
}

#[test]
fn originals_cannot_be_edited_but_removed() {
    let mut e = Editor::new(Document::new(vec![
        Block::paragraph("Antwort"),
        Block::original("<p>Alt</p>".into(), "Alt".into()),
    ]));
    e.move_to(Pos::new(1, 0), false);
    e.type_text("x");
    assert!(
        e.doc().is_original(2),
        "Tippen vor dem Zitat legt einen Absatz davor an"
    );
    assert_eq!(texts(&e)[1], "x");
    e.move_to(Pos::new(2, 0), false);
    e.move_to(Pos::new(2, 1), true);
    e.delete();
    assert_eq!(e.doc().blocks.len(), 2);
}

#[test]
fn selected_document_keeps_styles() {
    let mut e = Editor::new(Document::new(vec![
        Block::text(
            Kind::Paragraph,
            vec![Run::new("ab", Style::default()), Run::new("cd", bold())],
        ),
        Block::text(Kind::Bullet, vec![Run::new("ef", Style::default())]),
    ]));
    e.move_to(Pos::new(0, 1), false);
    e.move_to(Pos::new(1, 1), true);
    let part = e.selected_document();
    assert_eq!(part.blocks.len(), 2);
    assert_eq!(part.text(0), "bcd");
    assert_eq!(part.text(1), "e");
    // Einfügen eines Dokuments: erster Block verschmilzt mit der Cursorzeile.
    let mut f = editor(&["XY"]);
    f.move_to(Pos::new(0, 1), false);
    f.insert_document(part);
    assert_eq!(texts(&f), ["Xbcd", "eY"]);
    assert_eq!(kind(&f, 1), Some(Kind::Bullet));
}

#[test]
fn word_and_grapheme_steps() {
    let t = "Hallo, schöne Welt";
    assert_eq!(next_word(t, 0), 5);
    // Byte-Versätze: „ö“ hat zwei Bytes, Satzzeichen sind keine Wörter.
    assert_eq!(next_word(t, 5), 14);
    assert_eq!(prev_word(t, 19), 15);
    assert_eq!(prev_word(t, 15), 7);
    assert_eq!(next_grapheme("é", 0), "é".len());
    assert_eq!(prev_grapheme("a👍🏽", "a👍🏽".len()), 1);
}

/// Zufällige Bedienung (fester Startwert): Positionen bleiben gültig, Rückgängig bis zum Anfang
/// ergibt das Ausgangsdokument, Wiederholen bis zum Ende das Ergebnis.
#[test]
fn random_editing_undoes_completely() {
    let mut seed: u64 = 0x5eed_f00d;
    let mut next = move |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n.max(1) as u64) as usize
    };
    for round in 0..40 {
        let start = Document::new(vec![
            Block::paragraph("Hallo schöne Welt"),
            Block::text(Kind::Bullet, vec![Run::new("Punkt 👍🏽", bold())]),
            Block::image(7, (800, 600), 400),
            Block::paragraph(""),
            Block::original("<p>alt</p>".into(), "alt".into()),
        ]);
        let mut e = Editor::new(start.clone());
        for _ in 0..60 {
            let blocks = e.doc().blocks.len();
            let b = next(blocks);
            let pos = e.doc().clamp(Pos::new(b, next(e.doc().len(b) + 1)));
            match next(16) {
                0 => e.move_to(pos, false),
                1 => e.move_to(pos, true),
                2 | 3 => e.type_text(["a", " ", "ü", "*", "-", "1", "."][next(7)]),
                4 => e.enter(),
                5 => e.backspace(),
                6 => e.delete(),
                7 => e.toggle([Mark::Bold, Mark::Italic, Mark::Underline][next(3)]),
                8 => {
                    e.toggle_kind([Kind::Bullet, Kind::Number, Kind::Quote, Kind::Heading][next(4)])
                }
                9 => {
                    e.indent(next(2) == 0);
                }
                10 => e.insert("x\ny"),
                11 => e.insert_image(9, (100, 50), 80),
                12 => {
                    if let Some(i) = (0..blocks).find(|&i| e.doc().is_image(i)) {
                        e.resize_image(i, 30 + next(100) as u32, next(2) == 0);
                    }
                }
                13 => e.set_link(Some("https://example.org".into())),
                14 => {
                    let part = e.selected_document();
                    e.insert_document(part);
                }
                _ => e.replace_signature(vec![Block::paragraph("Gruß")]),
            }
            for p in [e.head(), e.anchor()] {
                assert_eq!(e.doc().clamp(p), p, "Runde {round}: Position außerhalb");
            }
            assert!(!e.doc().blocks.is_empty());
            let ids: std::collections::HashSet<u64> = e.doc().blocks.iter().map(|b| b.id).collect();
            assert_eq!(
                ids.len(),
                e.doc().blocks.len(),
                "Runde {round}: doppelte Kennung"
            );
        }
        let end = e.doc().clone();
        while e.undo() {}
        assert_eq!(*e.doc(), start, "Runde {round}: Rückgängig bis zum Anfang");
        while e.redo() {}
        assert_eq!(*e.doc(), end, "Runde {round}: Wiederholen bis zum Ende");
    }
}
