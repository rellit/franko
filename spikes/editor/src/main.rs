//! Spike M01: Iced-`text_editor` mit Markdown-Hervorhebung, Rechtschreib-Markierung und eigenem
//! Kontextmenü.
//!
//! Wegwerf-Code. Prüft headless mit `iced_test`:
//! - eigener `Highlighter` färbt Markdown (Überschrift, fett, Links) und Fehlerwörter ein,
//! - Rechtsklick auf ein Wort: `mouse_area` liefert Position und Klick, `Action::Click` +
//!   `Action::SelectWord` ergeben das Wort, das Menü liegt per `stack`/`pin` darüber,
//! - Wellenlinien: `highlighter::Format` kennt nur Farbe und Schrift (siehe ADR).
//!
//!     ICED_TEST_BACKEND=tiny-skia SNAP_DIR=… cargo run -p spike-editor

use std::ops::Range;

use iced::advanced::text::highlighter::{self, Highlighter};
use iced::widget::{button, column, container, mouse_area, pin, stack, text, text_editor};
use iced::{Color, Element, Event, Font, Length, Point, Theme, font, mouse};
use iced_test::Simulator;

const PAD: f32 = 12.0;

#[derive(Clone, PartialEq)]
struct SpellSettings {
    /// In Franko kommen die Fehlerstellen asynchron vom Systemprüfer; hier fest.
    misspelled: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
enum Kind {
    Heading,
    Strong,
    Link,
    Misspelled,
}

struct MdSpell {
    settings: SpellSettings,
    line: usize,
}

impl Highlighter for MdSpell {
    type Settings = SpellSettings;
    type Highlight = Kind;
    type Iterator<'a> = std::vec::IntoIter<(Range<usize>, Kind)>;

    fn new(settings: &Self::Settings) -> Self {
        MdSpell { settings: settings.clone(), line: 0 }
    }
    fn update(&mut self, new_settings: &Self::Settings) {
        self.settings = new_settings.clone();
        self.line = 0;
    }
    fn change_line(&mut self, line: usize) {
        self.line = line;
    }
    fn highlight_line(&mut self, line: &str) -> Self::Iterator<'_> {
        self.line += 1;
        let mut spans = Vec::new();
        if line.starts_with('#') {
            spans.push((0..line.len(), Kind::Heading));
            return spans.into_iter();
        }
        // **fett**
        let mut rest = 0;
        while let Some(start) = line[rest..].find("**").map(|i| i + rest) {
            let Some(end) = line[start + 2..].find("**").map(|i| i + start + 2) else { break };
            spans.push((start..end + 2, Kind::Strong));
            rest = end + 2;
        }
        // [Text](url)
        if let (Some(a), Some(b)) = (line.find('['), line.find(')')) {
            if a < b {
                spans.push((a..b + 1, Kind::Link));
            }
        }
        // Fehlerwörter (Byte-Bereiche, UTF-8-sicher über char_indices der Wortgrenzen)
        let mut word_start = None;
        for (i, c) in line.char_indices().chain([(line.len(), ' ')]) {
            if c.is_alphabetic() {
                word_start.get_or_insert(i);
            } else if let Some(s) = word_start.take() {
                if self.settings.misspelled.iter().any(|w| w == &line[s..i]) {
                    spans.push((s..i, Kind::Misspelled));
                }
            }
        }
        spans.sort_by_key(|(r, _)| r.start);
        spans.into_iter()
    }
    fn current_line(&self) -> usize {
        self.line
    }
}

fn to_format(kind: &Kind, _theme: &Theme) -> highlighter::Format<Font> {
    let bold = Font { weight: font::Weight::Semibold, ..Font::DEFAULT };
    match kind {
        Kind::Heading => highlighter::Format { color: Some(Color::from_rgb8(0x0F, 0x6E, 0x6E)), font: Some(bold) },
        Kind::Strong => highlighter::Format { color: None, font: Some(bold) },
        Kind::Link => highlighter::Format { color: Some(Color::from_rgb8(0x0F, 0x6E, 0x6E)), font: None },
        // tokens.json: color.light.spellError
        Kind::Misspelled => highlighter::Format { color: Some(Color::from_rgb8(0xC2, 0x41, 0x0C)), font: None },
    }
}

#[derive(Debug, Clone)]
enum Msg {
    Edit(text_editor::Action),
    Move(Point),
    RightPress,
    Pick(String),
}

struct State {
    content: text_editor::Content,
    settings: SpellSettings,
    pointer: Point,
    menu: Option<(Point, String)>,
}

impl State {
    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Edit(a) => self.content.perform(a),
            Msg::Move(p) => self.pointer = p,
            Msg::RightPress => {
                let local = Point::new(self.pointer.x - PAD, self.pointer.y - PAD);
                self.content.perform(text_editor::Action::Click(local));
                self.content.perform(text_editor::Action::SelectWord);
                if let Some(word) = self.content.selection() {
                    self.menu = Some((self.pointer, word));
                }
            }
            Msg::Pick(w) => {
                self.content
                    .perform(text_editor::Action::Edit(text_editor::Edit::Paste(w.into())));
                self.menu = None;
            }
        }
    }

    fn view(&self) -> Element<'_, Msg> {
        let editor = text_editor(&self.content)
            .padding(PAD)
            .height(Length::Fill)
            .highlight_with::<MdSpell>(self.settings.clone(), to_format)
            .on_action(Msg::Edit);
        let base = mouse_area(editor).on_move(Msg::Move).on_right_press(Msg::RightPress);
        let mut layers = stack![base];
        if let Some((at, word)) = &self.menu {
            let suggestions = if word == "Fehlr" { vec!["Fehler", "Fehlern"] } else { vec![] };
            let mut menu = column![text(format!("„{word}“")).size(12)].spacing(2);
            for s in suggestions {
                menu = menu.push(button(text(s).size(13)).on_press(Msg::Pick(s.into())));
            }
            menu = menu.push(button(text("Zum Wörterbuch hinzufügen").size(13)));
            layers = layers.push(pin(container(menu).padding(6).style(container::bordered_box)).x(at.x).y(at.y + 4.0));
        }
        layers.into()
    }
}

fn main() {
    let mut state = State {
        content: text_editor::Content::with_text(
            "Fehlr gleich am Anfang.\n# Überschrift\nEin **fetter** Satz mit [Link](https://example.org) und Tipfehler.",
        ),
        settings: SpellSettings { misspelled: vec!["Fehlr".into(), "Tipfehler".into()] },
        pointer: Point::ORIGIN,
        menu: None,
    };
    let mut results: Vec<(&str, bool)> = Vec::new();
    let size = (640.0, 260.0);

    let at = Point::new(PAD + 12.0, PAD + 8.0);
    let mut ui = Simulator::with_size(iced::Settings::default(), size, state.view());
    ui.point_at(at);
    let _ = ui.simulate([
        Event::Mouse(mouse::Event::CursorMoved { position: at }),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
    ]);
    let msgs: Vec<Msg> = ui.into_messages().collect();
    results.push(("mouse_area liefert Position und Rechtsklick über dem Editor", msgs.iter().any(|m| matches!(m, Msg::RightPress))));
    for m in msgs {
        state.update(m);
    }
    results.push((
        "Click + SelectWord ergibt das Wort unter dem Zeiger",
        state.menu.as_ref().is_some_and(|(_, w)| w == "Fehlr"),
    ));

    if let Ok(dir) = std::env::var("SNAP_DIR") {
        let mut ui = Simulator::with_size(iced::Settings::default(), size, state.view());
        let ok = ui
            .snapshot(&Theme::Light)
            .and_then(|s| s.matches_image(std::path::Path::new(&dir).join("editor-menue.png")))
            .is_ok();
        results.push(("Schnappschuss mit Hervorhebung und Menü", ok));
    }

    let mut ui = Simulator::with_size(iced::Settings::default(), size, state.view());
    let clicked = ui.click("Fehler").is_ok();
    let msgs: Vec<Msg> = ui.into_messages().collect();
    for m in msgs {
        state.update(m);
    }
    results.push((
        "Vorschlag ersetzt das Wort",
        clicked && state.content.text().starts_with("Fehler gleich"),
    ));

    for (name, ok) in results {
        println!("{} {name}", if ok { "ok  " } else { "FAIL" });
    }
}
