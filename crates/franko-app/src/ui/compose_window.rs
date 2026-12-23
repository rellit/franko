//! Verfassen-Fenster (M10) nach `docs/design/screens/franko-verfassen.png`: Leiste mit Senden
//! und Anhängen, Von (Identität mit Kontofarbe), An/Cc/Bcc als Chips mit Vorschlägen, Hinweise,
//! Betreff, Modus *Nur Text*/*Formatiert* mit Formatleiste, Editor, Anhänge und Sicherungsstand.
//!
//! Unten: Signatur und Sprache der Rechtschreibprüfung (M11); Fehler sind im Text markiert,
//! Rechtsklick zeigt Vorschläge. Signieren und Verschlüsseln kommen mit M12.
//!
//! Im Modus *Formatiert* (M16) schreibt man im WYSIWYG-Editor ([`super::rich_editor`]); die
//! Formatleiste zeigt, was an der Cursorposition gilt, bei einem gewählten Bild dessen Größen.

use std::fmt;

use franko_core::account::{Account, EditorMode};
use franko_core::i18n::tr;
use franko_core::richtext::{ImageSize, Kind};
use iced::widget::text_editor::{self, Binding, KeyPress};
use iced::widget::{
    Space, button, center, column, container, mouse_area, opaque, pick_list, row, stack,
    text_editor as editor, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, keyboard, window};

use super::identities::Choice;
use super::menu_button::ContextMenu;
use super::rich_editor::{self, RichEditor};
use super::{Ui, compose_highlight, style};
use crate::app::compose_rich::{self, RichMsg};
use crate::app::spell::SpellMsg;
use crate::app::{CloseChoice, ComposeMsg, Composer, Message, compose_ids as ids};
use crate::compose::{self, Field, Format};
use crate::icons::Icon;

pub const SEND: &str = "Senden";
pub const ATTACH: &str = "Anhängen";
pub const FROM: &str = "Von";
pub const SUBJECT: &str = "Betreff";
pub const CC_BCC: &str = "Cc / Bcc";
pub const PLAIN: &str = "Nur Text";
pub const FORMATTED: &str = "Formatiert";
pub const FORMATTED_HINT: &str = "Wird als HTML mit Textfassung versendet";
pub const BOLD: &str = "Fett (Strg+B)";
pub const ITALIC: &str = "Kursiv (Strg+I)";
pub const UNDERLINE: &str = "Unterstrichen (Strg+U)";
pub const LINK: &str = "Link (Strg+K)";
pub const HEADING: &str = "Überschrift";
pub const BULLETS: &str = "Aufzählung";
pub const NUMBERS: &str = "Nummerierte Liste";
pub const QUOTE: &str = "Zitat";
pub const IMAGE: &str = "Bild einfügen";
pub const SMALL: &str = "Klein";
pub const MEDIUM: &str = "Mittel";
pub const LARGE: &str = "Groß";
pub const ORIGINAL: &str = "Original";
pub const IMAGE_SIZE: &str = "Bildgröße";
pub const LINK_PLACEHOLDER: &str = "Adresse, z. B. https://example.org";
pub const LINK_APPLY: &str = "Übernehmen";
pub const LINK_REMOVE: &str = "Link entfernen";
pub const LINK_EDIT: &str = "Link bearbeiten …";
pub const LINK_ADD: &str = "Link einfügen …";
pub const CANCEL: &str = "Abbrechen";
pub const CUT: &str = "Ausschneiden";
pub const COPY: &str = "Kopieren";
pub const PASTE: &str = "Einfügen";
pub const PLAIN_HINT: &str = "Wird als reiner Text versendet";
pub const SEND_ANYWAY: &str = "Trotzdem senden";
pub const FORWARD_INLINE: &str = "Im Text";
pub const FORWARD_ATTACHED: &str = "Als Anhang";
pub const SAVED: &str = "Entwurf gespeichert";
pub const CLOSE_TITLE: &str = "Entwurf behalten?";
pub const CLOSE_TEXT: &str = "Der Entwurf wird im Ordner Entwürfe abgelegt; dort kannst du ihn später \
                              mit einem Doppelklick weiter schreiben.";
pub const KEEP: &str = "Entwurf behalten";
pub const DISCARD: &str = "Verwerfen";
pub const CONTINUE: &str = "Weiter schreiben";
pub const ADDRESS_PLACEHOLDER: &str = "Name oder Adresse";
pub const SIGNATURE: &str = "Signatur";
pub const NO_SIGNATURE: &str = "Keine";
pub const LANGUAGE: &str = "Rechtschreibung";
pub const NO_CHECK: &str = "Nicht prüfen";
pub const IGNORE: &str = "Ignorieren";
pub const ADD_WORD: &str = "Zum Wörterbuch hinzufügen";
pub const NO_SUGGESTIONS: &str = "Keine Vorschläge";
pub const LOADING_SUGGESTIONS: &str = "Vorschläge werden gesucht …";
pub const SIGN: &str = "Signieren";
pub const ENCRYPT: &str = "Verschlüsseln";
pub const LOOKUP_BUTTON: &str = "Schlüssel suchen";
pub const LOOKUP_BUSY: &str = "Suche läuft …";
pub const OFFER_ACCEPT: &str = "Schlüssel übernehmen";
pub const SIGN_ONLY: &str = "Nur signieren";
pub const NOT_NOW: &str = "Nicht jetzt";
pub const UNLOCK: &str = "Entsperren";
pub const NO_OWN_KEY: &str = "Kein eigener Schlüssel für diese Identität – Einstellungen → Schlüssel & \
     Zertifikate";

/// Eine Identität in der Auswahl „Von“.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityChoice {
    pub index: usize,
    pub label: String,
    pub color: usize,
}

impl fmt::Display for IdentityChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// Auswahl „Von“: alle Identitäten aller Konten.
pub fn identity_choices(accounts: &[Account]) -> Vec<IdentityChoice> {
    compose::identities(accounts)
        .into_iter()
        .enumerate()
        .filter_map(|(index, (a, i))| {
            let account = accounts.get(a)?;
            let identity = account.identities.get(i)?;
            let label = if identity.name.trim().is_empty() {
                identity.address.clone()
            } else {
                format!("{}  <{}>", identity.name, identity.address)
            };
            Some(IdentityChoice {
                index,
                label,
                color: account.color,
            })
        })
        .collect()
}

/// Was das Fenster neben dem Zustand braucht.
pub struct ComposeCtx<'a> {
    pub accounts: &'a [Account],
    /// Signaturen zur Auswahl (M11).
    pub signatures: &'a franko_core::signature::Signatures,
    /// Wörterbücher der Rechtschreibprüfung; leer: Hinweis statt Auswahl, `None`: noch nicht
    /// geladen.
    pub languages: Option<&'a [String]>,
    /// „Entwurf gespeichert · 10:12“.
    pub saved: Option<String>,
    /// Signieren und Verschlüsseln (M12).
    pub crypto: crate::app::compose_crypto::CryptoPlan,
}

pub fn view<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    ctx: ComposeCtx<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ComposeMsg| Message::Compose(window, m);
    let pad = ui.gap(4);

    // Leiste oben.
    let send = button(
        row![
            ui.icon(Icon::Send, t.size.icon_regular, p.on_accent),
            ui.text(tr(SEND), scale.list_unread, p.on_accent),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1) + 2.0, ui.gap(3)])
    .on_press_maybe((!c.sending).then(|| msg(ComposeMsg::Send)))
    .style(style::primary_button(p, t.radius.medium));
    let attach = ui.tip(
        button(
            row![
                ui.icon(Icon::Paperclip, t.size.icon_regular, p.text_secondary),
                ui.text(tr(ATTACH), scale.list, p.text),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(1) + 2.0, ui.gap(2)])
        .on_press(msg(ComposeMsg::Attach))
        .style(style::flat_button(p, t.radius.small)),
        tr("Dateien anhängen (oder auf das Fenster ziehen)"),
    );
    let mut bar = row![send, ui.vline().height(24), attach]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);
    if let Some(method) = ctx.crypto.method {
        let plan = &ctx.crypto;
        let switch =
            |icon: Icon, label: &'static str, active: bool, enabled: bool, m: ComposeMsg| {
                let color = if active {
                    p.accent_text
                } else if enabled {
                    p.text
                } else {
                    p.text_tertiary
                };
                let b = button(
                    row![
                        ui.icon(icon, t.size.icon_regular, color),
                        ui.text(tr(label), scale.list_unread, color),
                    ]
                    .spacing(ui.gap(1))
                    .align_y(Alignment::Center),
                )
                .padding([ui.gap(1) + 2.0, ui.gap(2)])
                .on_press_maybe((enabled || active).then(|| msg(m)))
                .style(style::toggle_button(p, active, t.radius.medium));
                if enabled || active {
                    Element::from(b)
                } else {
                    ui.tip(b, tr(NO_OWN_KEY))
                }
            };
        bar = bar
            .push(ui.vline().height(24))
            .push(switch(
                Icon::CircleCheck,
                SIGN,
                c.draft.sign,
                plan.can_sign(),
                ComposeMsg::ToggleSign,
            ))
            .push(switch(
                Icon::Lock,
                ENCRYPT,
                c.draft.encrypt,
                plan.own.is_some(),
                ComposeMsg::ToggleEncrypt,
            ))
            .push(ui.text(
                crate::crypto::method_name(method),
                scale.meta,
                p.text_tertiary,
            ));
    }
    if let Some(fw) = &c.forwarded {
        let toggle = |label: &'static str, attached: bool| {
            let active = fw.attached == attached;
            button(ui.text(
                tr(label),
                scale.meta,
                if active {
                    p.accent_text
                } else {
                    p.text_secondary
                },
            ))
            .padding([ui.gap(0), ui.gap(2)])
            .on_press(msg(ComposeMsg::ForwardAttached(attached)))
            .style(style::toggle_button(p, active, t.radius.small))
        };
        bar = bar.push(Space::new().width(Length::Fill)).push(
            container(
                row![
                    toggle(FORWARD_INLINE, false),
                    toggle(FORWARD_ATTACHED, true)
                ]
                .spacing(2),
            )
            .padding(2)
            .style(style::card(p.background, p.border_soft, t.radius.small)),
        );
    }
    let bar = container(bar)
        .padding([ui.gap(2), pad])
        .width(Length::Fill)
        .style(style::fill(p.sidebar));

    // Kopfzeilen.
    let label_width = 72.0;
    let label = move |s: &'static str| {
        container(ui.text(tr(s), scale.list, p.text_secondary)).width(label_width)
    };
    let choices = identity_choices(ctx.accounts);
    let selected = compose::identities(ctx.accounts)
        .iter()
        .position(|(a, i)| {
            ctx.accounts.get(*a).map(|acc| &acc.id) == c.draft.account.as_ref()
                && *i == c.draft.identity
        })
        .and_then(|n| choices.get(n).cloned());
    let dot_color = selected.as_ref().map_or(p.text_tertiary, |s| {
        super::main_window::account_color(ui, s.color)
    });
    let from = row![
        label(FROM),
        container(
            row![
                container(Space::new().width(8).height(8)).style(move |_: &iced::Theme| {
                    container::Style {
                        background: Some(Background::Color(dot_color)),
                        border: Border {
                            radius: 4.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }),
                pick_list(choices, selected, move |choice: IdentityChoice| {
                    msg(ComposeMsg::From(choice.index))
                })
                .text_size(scale.list.size)
                .padding([ui.gap(1), ui.gap(2)])
                .style(style::select(p, t.radius.medium))
                .menu_style(style::menu(p, t.radius.small)),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center)
        ),
    ]
    .align_y(Alignment::Center);

    let mut head = column![from, ui.hline_soft()].spacing(ui.gap(2));
    let fields: &[Field] = if c.draft.show_cc {
        &Field::ALL
    } else {
        &[Field::To]
    };
    for field in fields {
        head = head.push(address_row(ui, window, c, *field, label_width, &ctx.crypto));
        if c.suggest_field == Some(*field) && !c.suggestions.is_empty() {
            head = head.push(suggestions(ui, window, c, *field, label_width));
        }
        head = head.push(ui.hline_soft());
    }
    // „Trotzdem senden“ einmal, am letzten Hinweis.
    for (n, w) in c.warnings.iter().enumerate() {
        let last = n + 1 == c.warnings.len();
        head = head.push(banner(
            ui,
            w.text(),
            last.then(|| msg(ComposeMsg::SendAnyway)),
        ));
    }
    if let Some(b) = crypto_banner(ui, window, c, &ctx.crypto) {
        head = head.push(b);
    }
    if let Some(problem) = &c.problem {
        head = head.push(
            container(ui.text(problem.as_str(), scale.list, p.danger)).padding([ui.gap(1), 0.0]),
        );
    }
    if let Some((_, input)) = &c.unlock {
        let mut unlock = button(ui.text(tr(UNLOCK), scale.list, p.on_accent))
            .padding([ui.gap(1), ui.gap(3)])
            .style(style::primary_button(p, t.radius.small));
        if !input.is_empty() {
            unlock = unlock.on_press(msg(ComposeMsg::UnlockSigner));
        }
        head = head.push(
            row![
                text_input(tr("Passphrase"), input.as_str())
                    .id(ids::PASSPHRASE)
                    .secure(true)
                    .on_input(move |v| msg(ComposeMsg::SignPassphrase(v)))
                    .on_submit(msg(ComposeMsg::UnlockSigner))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.list.size)
                    .width(Length::Fixed(300.0))
                    .style(style::input(p, t.radius.medium)),
                unlock,
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }
    let subject = row![
        label(SUBJECT),
        text_input("", &c.draft.subject)
            .id(ids::SUBJECT)
            .on_input(move |s| msg(ComposeMsg::Subject(s)))
            .on_submit(msg(ComposeMsg::SubjectSubmit))
            .size(scale.preview_subject.size)
            .font(style::font_for_weight(scale.preview_subject.weight))
            .padding([ui.gap(1), 0.0])
            .style(style::bare_input(p)),
    ]
    .align_y(Alignment::Center);
    head = head.push(subject).push(ui.hline_soft());

    // Modus und Formatleiste.
    let formatted = c.draft.mode == EditorMode::Formatted;
    let mode = |label: &'static str, m: EditorMode| {
        let active = c.draft.mode == m;
        button(ui.text(
            tr(label),
            if active {
                scale.list_unread
            } else {
                scale.list
            },
            if active { p.text } else { p.text_secondary },
        ))
        .padding([ui.gap(1), ui.gap(2)])
        .on_press(msg(ComposeMsg::Mode(m)))
        .style(style::toggle_button(p, active, t.radius.small))
    };
    let mut tools = row![
        container(
            row![
                mode(PLAIN, EditorMode::Plain),
                mode(FORMATTED, EditorMode::Formatted)
            ]
            .spacing(2)
        )
        .padding(2)
        .style(style::card(p.field, p.border_soft, t.radius.medium)),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);
    if formatted {
        tools = tools
            .push(Space::new().width(ui.gap(2)))
            .push(format_buttons(
                ui,
                &c.rich,
                c.link.is_some(),
                true,
                Some(ids::IMAGE),
                move |f| msg(ComposeMsg::Format(f)),
            ));
        if let Some(sizes) = image_size_buttons(ui, &c.rich, move |size| {
            msg(ComposeMsg::Rich(RichMsg::ImageSize(size)))
        }) {
            tools = tools.push(Space::new().width(ui.gap(2))).push(sizes);
        }
    }
    let hint = if formatted && compose_rich::selected_image(&c.rich).is_none() {
        Some(FORMATTED_HINT)
    } else if !formatted {
        Some(PLAIN_HINT)
    } else {
        None
    };
    tools = tools.push(Space::new().width(Length::Fill));
    if let Some(hint) = hint {
        tools = tools.push(ui.text(tr(hint), scale.meta, p.text_tertiary));
    }
    let mut head = column![head, tools].spacing(ui.gap(2));
    if formatted && let Some(link) = &c.link {
        head = head.push(link_bar(ui, link, ids::LINK, move |m| {
            Message::Compose(window, ComposeMsg::Rich(m))
        }));
    }

    // Editor: im Modus Formatiert WYSIWYG, sonst Text mit hervorgehobenen Rechtschreibfehlern;
    // Rechtsklick für Vorschläge.
    let top = ui.gap(3);
    let editor: Element<'a, Message> = if formatted {
        rich_area(ui, window, c, pad, top)
    } else {
        plain_area(ui, window, c, pad, top)
    };

    // Anhänge und Sicherungsstand.
    let mut files = row![].spacing(ui.gap(2)).align_y(Alignment::Center);
    for f in c.draft.attachments() {
        let file = f.file;
        files = files.push(
            container(
                row![
                    ui.icon(Icon::Paperclip, t.size.icon_small, p.text_secondary),
                    ui.text(f.name.as_str(), scale.list, p.text),
                    ui.text(compose::human_size(f.size), scale.meta, p.text_secondary),
                    ui.tip(
                        button(ui.icon(Icon::X, t.size.icon_small, p.text_secondary))
                            .padding(2)
                            .on_press(msg(ComposeMsg::RemoveFile(file)))
                            .style(style::flat_button(p, t.radius.small)),
                        tr("Anhang entfernen"),
                    ),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }
    let has_saved = ctx.saved.is_some();
    let saved = ctx
        .saved
        .map(|at| ui.text(format!("{} · {at}", tr(SAVED)), scale.meta, p.text_tertiary));
    let mut foot = row![files.wrap()]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);
    foot = foot.push(Space::new().width(Length::Fill));
    if let Some(saved) = saved {
        foot = foot.push(saved);
    }
    let options = options_row(ui, window, c, ctx.signatures, ctx.languages);

    let mut page = column![
        bar,
        ui.hline(),
        container(head).padding([ui.gap(3), pad]),
        ui.hline(),
        editor,
    ];
    if c.draft.attachments().next().is_some() || has_saved {
        page = page
            .push(ui.hline())
            .push(container(foot).padding([ui.gap(2), pad]));
    }
    page = page
        .push(ui.hline())
        .push(container(options).padding([ui.gap(1) + 2.0, pad]));
    let page: Element<'a, Message> = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text))
        .into();
    if c.closing {
        stack![page, close_dialog(ui, window)].into()
    } else {
        page
    }
}

/// Knöpfe der Formatleiste (auch auf der Seite „Signaturen“): `full` mit Überschrift, Listen
/// und Zitat; `image_id` gibt dem Bildknopf eine Kennung (für Tests).
pub fn format_buttons<'a>(
    ui: Ui<'a>,
    editor: &franko_core::richtext::Editor,
    link_open: bool,
    full: bool,
    image_id: Option<&'static str>,
    on: impl Fn(Format) -> Message + 'a,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let marks = editor.marks();
    let kind = editor.kind_at();
    let fmt = |face: Element<'a, Message>, tip: &'static str, format: Format, active: bool| {
        ui.tip(
            button(container(face).center_x(20).center_y(20))
                .padding([ui.gap(1) - 1.0, ui.gap(1)])
                .on_press(on(format))
                .style(style::toggle_button(p, active, t.radius.small)),
            tr(tip),
        )
    };
    let glyph = |g: &'a str, font: iced::Font| -> Element<'a, Message> {
        iced::widget::text(g)
            .size(scale.list_unread.size)
            .font(font)
            .color(p.text_secondary)
            .into()
    };
    let semi = style::font_for_weight(scale.list_unread.weight);
    let italic = iced::Font {
        style: iced::font::Style::Italic,
        ..style::INTER
    };
    let icon = |i: Icon| -> Element<'a, Message> {
        ui.icon(i, t.size.icon_small, p.text_secondary).into()
    };
    let underline: Element<'a, Message> = column![
        glyph("U", style::INTER),
        container(Space::new().width(9).height(1)).style(move |_: &iced::Theme| {
            container::Style::default().background(p.text_secondary)
        })
    ]
    .align_x(Alignment::Center)
    .into();
    let mut tools = row![
        fmt(glyph("B", semi), BOLD, Format::Bold, marks.bold),
        fmt(glyph("I", italic), ITALIC, Format::Italic, marks.italic),
        fmt(underline, UNDERLINE, Format::Underline, marks.underline),
        fmt(
            icon(Icon::Link),
            LINK,
            Format::Link,
            marks.link.is_some() || link_open,
        ),
    ]
    .spacing(ui.gap(1))
    .align_y(Alignment::Center);
    if full {
        tools = tools
            .push(Space::new().width(ui.gap(1)))
            .push(fmt(
                glyph("H", semi),
                HEADING,
                Format::Heading,
                kind == Some(Kind::Heading),
            ))
            .push(fmt(
                glyph("•", style::INTER),
                BULLETS,
                Format::Bullets,
                kind == Some(Kind::Bullet),
            ))
            .push(fmt(
                glyph("1.", style::INTER),
                NUMBERS,
                Format::Numbers,
                kind == Some(Kind::Number),
            ))
            .push(fmt(
                glyph("“", style::INTER),
                QUOTE,
                Format::Quote,
                kind == Some(Kind::Quote),
            ));
    }
    let image: Element<'a, Message> = match image_id {
        Some(id) => container(icon(Icon::Image)).id(id).into(),
        None => icon(Icon::Image),
    };
    tools
        .push(Space::new().width(ui.gap(1)))
        .push(fmt(image, IMAGE, Format::Image, false))
        .into()
}

/// Größen für das gewählte Bild (Klein, Mittel, Groß, Original); `None` ohne gewähltes Bild.
pub fn image_size_buttons<'a>(
    ui: Ui<'a>,
    editor: &franko_core::richtext::Editor,
    on: impl Fn(ImageSize) -> Message,
) -> Option<Element<'a, Message>> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let b = compose_rich::selected_image(editor)?;
    let current = editor.doc().image_width(b);
    let natural = match &editor.doc().blocks[b].content {
        franko_core::richtext::Content::Image { natural, .. } => *natural,
        _ => (0, 0),
    };
    let active_size = active_size(current, natural);
    let mut sizes = row![].spacing(2);
    for (label, size) in image_sizes() {
        let active = active_size == Some(size);
        sizes = sizes.push(
            button(ui.text(
                tr(label),
                scale.meta,
                if active { p.text } else { p.text_secondary },
            ))
            .padding([ui.gap(1) - 2.0, ui.gap(2) - 2.0])
            .on_press(on(size))
            .style(style::toggle_button(p, active, t.radius.small)),
        );
    }
    Some(
        container(sizes)
            .padding(2)
            .style(style::card(p.field, p.border_soft, t.radius.medium))
            .into(),
    )
}

/// Größe, die zur Breite eines Bilds passt. Bei kleinen Bildern ergeben mehrere Größen dieselbe
/// Breite: Es zählt die erste.
fn active_size(current: Option<u32>, natural: (u32, u32)) -> Option<ImageSize> {
    image_sizes()
        .into_iter()
        .map(|(_, size)| size)
        .find(|size| current == Some(size.width(natural)))
}

/// Größen im Bildmenü.
fn image_sizes() -> [(&'static str, ImageSize); 4] {
    [
        (SMALL, ImageSize::Small),
        (MEDIUM, ImageSize::Medium),
        (LARGE, ImageSize::Large),
        (ORIGINAL, ImageSize::Original),
    ]
}

/// Modus *Nur Text*: Texteditor mit Fehlern, Rechtsklick für Vorschläge.
fn plain_area<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    pad: f32,
    top: f32,
) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let msg = move |m: ComposeMsg| Message::Compose(window, m);
    let editor = editor(&c.editor)
        .id(ids::EDITOR)
        .placeholder("Text")
        .on_action(move |a| msg(ComposeMsg::Edit(a)))
        .highlight_with::<compose_highlight::ComposeHighlighter>(
            compose_highlight::Settings {
                formatted: false,
                misspelled: c.spell.misspelled.clone(),
                generation: c.spell.generation,
            },
            compose_highlight::format,
        )
        .key_binding(move |kp| key_binding(window, kp))
        .size(scale.mail_body.size)
        .height(Length::Fill)
        .padding([top, pad])
        .style(move |_, _| text_editor::Style {
            background: Background::Color(p.background),
            border: Border::default(),
            placeholder: p.text_tertiary,
            value: p.text,
            selection: p.selection,
        });
    // Position im Text (ohne Innenabstand), wie der Editor sie für Klicks rechnet.
    let editor = mouse_area(editor)
        .on_move(move |at| {
            Message::Spell(SpellMsg::Pointer(
                window,
                Point::new(at.x - pad, at.y - top),
            ))
        })
        .on_right_press(Message::Spell(SpellMsg::Context(window)));
    // Vorschläge unter dem Wort, in einer Ebene darüber; ein Klick daneben schließt sie nur.
    let (menu, at): (Element<'a, Message>, Point) = match &c.spell.menu {
        Some(menu) => (
            spell_menu(ui, window, menu),
            Point::new(
                menu.at.x + pad,
                menu.at.y + top + scale.mail_body.size * 1.5,
            ),
        ),
        None => (Space::new().into(), Point::ORIGIN),
    };
    ContextMenu::new(
        editor,
        menu,
        c.spell.menu.is_some(),
        Message::Spell(SpellMsg::CloseMenu(window)),
    )
    .width(SPELL_MENU_WIDTH)
    .at(at)
    .into()
}

/// Modus *Formatiert*: WYSIWYG-Editor mit Kontextmenü (Rechtschreibung, Zwischenablage, Link,
/// Bildgröße).
fn rich_area<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    pad: f32,
    top: f32,
) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let editor = RichEditor::new(&c.rich, rich_editor::Colors::from_palette(&p), move |a| {
        Message::Compose(window, ComposeMsg::Rich(RichMsg::Edit(a)))
    })
    .id(ids::EDITOR)
    .images(&c.images)
    .originals(&c.originals)
    .misspelled(&c.spell.misspelled)
    .size(scale.mail_body.size)
    .padding([top, pad])
    .placeholder("Text")
    .known_width(c.rich_width);
    let editor = container(editor)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(style::surface(p.background, p.text));
    let open = c.rich_menu.is_some();
    let (menu, at): (Element<'a, Message>, Point) = match &c.rich_menu {
        Some(menu) => (
            rich_menu(ui, window, c, menu),
            Point::new(menu.at.x, menu.at.y + scale.mail_body.size * 0.8),
        ),
        None => (Space::new().into(), Point::ORIGIN),
    };
    ContextMenu::new(
        editor,
        menu,
        open,
        Message::Compose(window, ComposeMsg::Rich(RichMsg::CloseMenu)),
    )
    .width(SPELL_MENU_WIDTH)
    .at(at)
    .into()
}

/// Kontextmenü im Modus *Formatiert*: Vorschläge (bei einem Fehler), Zwischenablage, Link und
/// Größen eines gewählten Bilds.
fn rich_menu<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    menu: &'a crate::app::compose_rich::RichMenu,
) -> Element<'a, Message> {
    use crate::ui::rich_editor::Action;
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let rich = move |m: RichMsg| Some(Message::Compose(window, ComposeMsg::Rich(m)));
    let entry = move |label: &'static str, message: Option<Message>| {
        let color = if message.is_some() {
            p.text
        } else {
            p.text_tertiary
        };
        button(ui.text(tr(label), scale.list, color))
            .width(Length::Fill)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press_maybe(message)
            .style(style::flat_button(p, t.radius.small))
    };
    let mut col = column![].spacing(2);
    if let Some(spell) = &c.spell.menu {
        col = col.push(spell_entries(ui, window, spell)).push(ui.hline());
    }
    if let Some(b) = menu.image {
        let natural = match &c.rich.doc().blocks[b].content {
            franko_core::richtext::Content::Image { natural, .. } => *natural,
            _ => (0, 0),
        };
        let active = active_size(c.rich.doc().image_width(b), natural);
        col = col.push(ui.text(tr(IMAGE_SIZE), scale.meta, p.text_tertiary));
        for (label, size) in image_sizes() {
            let active = active == Some(size);
            col = col.push(
                button(ui.text(tr(label), scale.list, p.text))
                    .width(Length::Fill)
                    .padding([ui.gap(1), ui.gap(2)])
                    .on_press(Message::Compose(
                        window,
                        ComposeMsg::Rich(RichMsg::ImageSize(size)),
                    ))
                    .style(style::toggle_button(p, active, t.radius.small)),
            );
        }
        col = col.push(ui.hline());
    }
    col = col
        .push(entry(
            CUT,
            menu.selection
                .then(|| rich(RichMsg::Edit(Action::Cut)))
                .flatten(),
        ))
        .push(entry(
            COPY,
            menu.selection
                .then(|| rich(RichMsg::Edit(Action::Copy)))
                .flatten(),
        ))
        .push(entry(PASTE, rich(RichMsg::Edit(Action::Paste))));
    if menu.image.is_none() {
        col = col.push(ui.hline()).push(entry(
            if menu.link { LINK_EDIT } else { LINK_ADD },
            Some(Message::Compose(window, ComposeMsg::Format(Format::Link))),
        ));
        if menu.link {
            col = col.push(entry(LINK_REMOVE, rich(RichMsg::LinkRemove)));
        }
    }
    container(col)
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium))
        .into()
}

/// Linkleiste: Adresse, Übernehmen, Entfernen, Abbrechen.
pub fn link_bar<'a>(
    ui: Ui<'a>,
    link: &'a crate::app::compose_rich::LinkEdit,
    input_id: &'static str,
    rich: impl Fn(RichMsg) -> Message + Copy + 'a,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut bar = row![
        ui.icon(Icon::Link, t.size.icon_small, p.text_secondary),
        text_input(tr(LINK_PLACEHOLDER), &link.url)
            .id(input_id)
            .on_input(move |s| rich(RichMsg::LinkInput(s)))
            .on_submit(rich(RichMsg::LinkApply))
            .size(scale.list.size)
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::input(p, t.radius.small)),
        button(ui.text(tr(LINK_APPLY), scale.list, p.on_accent))
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(rich(RichMsg::LinkApply))
            .style(style::primary_button(p, t.radius.small)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    if link.existing {
        bar = bar.push(
            button(ui.text(tr(LINK_REMOVE), scale.list, p.text))
                .padding([ui.gap(1), ui.gap(2)])
                .on_press(rich(RichMsg::LinkRemove))
                .style(style::flat_button(p, t.radius.small)),
        );
    }
    bar.push(
        button(ui.text(tr(CANCEL), scale.list, p.text_secondary))
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(rich(RichMsg::LinkCancel))
            .style(style::flat_button(p, t.radius.small)),
    )
    .into()
}

/// Untere Leiste: Signatur und Sprache der Rechtschreibprüfung.
fn options_row<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    signatures_list: &'a franko_core::signature::Signatures,
    languages: Option<&'a [String]>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let picker = move |label: &'static str,
                       list: Vec<Choice>,
                       value: Option<&String>,
                       on: Box<dyn Fn(Option<String>) -> Message + 'a>|
          -> Element<'a, Message> {
        let current = list
            .iter()
            .find(|c| c.value.as_ref() == value)
            .or_else(|| list.first())
            .cloned();
        row![
            ui.text(tr(label), scale.meta, p.text_secondary),
            pick_list(list, current, move |c: Choice| on(c.value))
                .text_size(scale.meta.size)
                .padding([ui.gap(0), ui.gap(2)])
                .style(style::select(p, t.radius.small))
                .menu_style(style::menu(p, t.radius.small)),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center)
        .into()
    };
    let mut signatures = vec![Choice {
        value: None,
        label: tr(NO_SIGNATURE).to_owned(),
    }];
    signatures.extend(signatures_list.list.iter().map(|s| Choice {
        value: Some(s.id.clone()),
        label: s.name.clone(),
    }));
    let mut out = row![picker(
        SIGNATURE,
        signatures,
        c.draft.signature.as_ref(),
        Box::new(move |id| Message::Compose(window, ComposeMsg::Signature(id))),
    )]
    .spacing(ui.gap(4))
    .align_y(Alignment::Center);
    if languages.is_some_and(|l| l.is_empty()) {
        // Ohne Wörterbuch: Hinweis und Link zu Einstellungen → Schreiben (dort steht, was zu
        // installieren ist, und „Erneut suchen“).
        out = out.push(
            row![
                ui.text(
                    tr(crate::app::spell::NO_DICTIONARY),
                    ui.t.typography.scale.meta,
                    ui.p.text_tertiary,
                ),
                button(ui.text(
                    tr(super::dictionary_page::SET_UP),
                    ui.t.typography.scale.meta,
                    ui.p.accent_text,
                ))
                .padding([0.0, ui.gap(1)])
                .on_press(Message::Spell(SpellMsg::SetUp))
                .style(style::flat_button(ui.p, ui.t.radius.small)),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        );
    }
    if let Some(languages) = languages.filter(|l| !l.is_empty()) {
        let mut langs = vec![Choice {
            value: None,
            label: tr(NO_CHECK).to_owned(),
        }];
        langs.extend(languages.iter().map(|l| Choice {
            value: Some(l.clone()),
            label: l.clone(),
        }));
        out = out.push(picker(
            LANGUAGE,
            langs,
            c.spell.lang.as_ref(),
            Box::new(move |lang| Message::Spell(SpellMsg::Language(window, lang))),
        ));
    }
    out.into()
}

/// Kontextmenü eines Fehlers: Vorschläge, Ignorieren, ins Wörterbuch.
fn spell_menu<'a>(
    ui: Ui<'a>,
    window: window::Id,
    menu: &'a crate::app::spell::SpellMenu,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    container(spell_entries(ui, window, menu))
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium))
        .into()
}

/// Einträge zu einem Fehler: Vorschläge, Ignorieren, ins Wörterbuch.
fn spell_entries<'a>(
    ui: Ui<'a>,
    window: window::Id,
    menu: &'a crate::app::spell::SpellMenu,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let entry = move |label: String, color: Color, message: Option<Message>| {
        button(ui.text(label, scale.list, color))
            .width(Length::Fill)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press_maybe(message)
            .style(style::flat_button(p, t.radius.small))
    };
    let mut col = column![].spacing(2);
    match &menu.suggestions {
        None => {
            col = col.push(entry(
                tr(LOADING_SUGGESTIONS).to_owned(),
                p.text_tertiary,
                None,
            ))
        }
        Some(list) if list.is_empty() => {
            col = col.push(entry(tr(NO_SUGGESTIONS).to_owned(), p.text_tertiary, None));
        }
        Some(list) => {
            for word in list {
                col = col.push(entry(
                    word.clone(),
                    p.text,
                    Some(Message::Spell(SpellMsg::Replace(window, word.clone()))),
                ));
            }
        }
    }
    col = col
        .push(ui.hline())
        .push(entry(
            tr(IGNORE).to_owned(),
            p.text,
            Some(Message::Spell(SpellMsg::Ignore(window))),
        ))
        .push(entry(
            tr(ADD_WORD).to_owned(),
            p.text,
            Some(Message::Spell(SpellMsg::AddWord(window))),
        ));
    col.into()
}

/// Breite des Menüs mit Vorschlägen.
const SPELL_MENU_WIDTH: f32 = 240.0;

/// Tasten im Texteditor (*Nur Text*): Strg+Enter sendet.
fn key_binding(window: window::Id, kp: KeyPress) -> Option<Binding<Message>> {
    if kp.modifiers.command()
        && !kp.modifiers.alt()
        && kp.key.as_ref() == keyboard::Key::Named(keyboard::key::Named::Enter)
    {
        return Some(Binding::Custom(Message::Compose(window, ComposeMsg::Send)));
    }
    Binding::from_key_press(kp)
}

/// Zeile eines Empfängerfelds: Chips, Eingabe, rechts „Cc / Bcc“.
fn address_row<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    field: Field,
    label_width: f32,
    plan: &crate::app::compose_crypto::CryptoPlan,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ComposeMsg| Message::Compose(window, m);
    let mut chips = row![].spacing(ui.gap(1)).align_y(Alignment::Center);
    for (i, chip) in c.draft.recipients[field.index()].iter().enumerate() {
        let valid = compose::is_valid(chip);
        let (name, email) = compose::chip_parts(chip);
        let mut inner = row![ui.text(name, scale.list, p.text)]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center);
        if let Some(email) = email {
            inner = inner.push(ui.text(email, scale.meta, p.text_secondary));
        }
        // Mit „Verschlüsseln“: Schloss bei vorhandenem Schlüssel, Hinweis bei fehlendem (M12).
        let lacks_key =
            c.draft.encrypt && valid && compose::chip_address(chip).is_some_and(|a| plan.lacks(&a));
        let offered = lacks_key
            && compose::chip_address(chip).is_some_and(|a| plan.offered_for(&a).is_some());
        if c.draft.encrypt && valid {
            inner = inner.push(if lacks_key {
                ui.icon(Icon::Info, t.size.icon_small, p.warning_text)
            } else {
                ui.icon(Icon::Lock, t.size.icon_small, p.success)
            });
        }
        inner = inner.push(
            button(ui.icon(Icon::X, t.size.icon_small, p.text_secondary))
                .padding(1)
                .on_press(msg(ComposeMsg::RemoveChip(field, i)))
                .style(style::flat_button(p, t.radius.small)),
        );
        let (background, border) = if valid && !lacks_key {
            (p.field, p.border)
        } else {
            (p.warning_background, p.warning)
        };
        let chip: Element<'a, Message> = container(inner)
            .padding([ui.gap(0) + 1.0, ui.gap(2)])
            .style(style::card(background, border, 999.0))
            .into();
        chips = chips.push(if !valid {
            ui.tip(chip, tr("Keine gültige Adresse"))
        } else if offered {
            ui.tip(
                chip,
                tr("Schlüssel angeboten – übernimm ihn, um zu verschlüsseln"),
            )
        } else if lacks_key {
            ui.tip(
                chip,
                tr("Kein Schlüssel – so lässt sich nicht verschlüsseln"),
            )
        } else {
            chip
        });
    }
    chips = chips.push(
        text_input(
            if c.draft.recipients[field.index()].is_empty() {
                tr(ADDRESS_PLACEHOLDER)
            } else {
                ""
            },
            &c.inputs[field.index()],
        )
        .id(ids::field(field))
        .on_input(move |s| msg(ComposeMsg::Input(field, s)))
        .on_submit(msg(ComposeMsg::Submit(field)))
        .size(scale.list.size)
        .padding([ui.gap(1), 0.0])
        .width(240)
        .style(style::bare_input(p)),
    );
    let mut line = row![
        container(ui.text(tr(field.label()), scale.list, p.text_secondary)).width(label_width),
        container(chips.wrap().vertical_spacing(ui.gap(1))).width(Length::Fill),
    ]
    .spacing(0)
    .align_y(Alignment::Center);
    if field == Field::To {
        line = line.push(
            button(ui.text(CC_BCC, scale.list_unread, p.accent_text))
                .padding([ui.gap(0), ui.gap(1)])
                .on_press(msg(ComposeMsg::ToggleCc))
                .style(style::flat_button(p, t.radius.small)),
        );
    }
    line.into()
}

/// Vorschläge unter einem Feld; der hervorgehobene wird mit Enter/Tab übernommen.
fn suggestions<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    field: Field,
    label_width: f32,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut list = column![].spacing(2);
    for (i, k) in c.suggestions.iter().enumerate() {
        let active = i == c.highlighted;
        let mut line = row![].spacing(ui.gap(2)).align_y(Alignment::Center);
        if let Some(name) = &k.name {
            line = line.push(ui.text(name.as_str(), scale.list, p.text));
        }
        line = line.push(ui.text(k.email.as_str(), scale.meta, p.text_secondary));
        list = list.push(
            button(line)
                .width(Length::Fill)
                .padding([ui.gap(1), ui.gap(2)])
                .on_press(Message::Compose(window, ComposeMsg::Pick(field, i)))
                .style(style::toggle_button(p, active, t.radius.small)),
        );
    }
    row![
        Space::new().width(label_width),
        container(list)
            .padding(ui.gap(1))
            .max_width(520)
            .style(style::card(p.background, p.border, t.radius.medium)),
    ]
    .into()
}

/// Hinweis vor dem Senden mit „Trotzdem senden“.
/// Hinweise zu Verschlüsseln: fehlende Schlüssel (mit Schlüsselsuche und „Nur signieren“) oder der
/// Vorschlag, zu verschlüsseln, wenn alle Schlüssel vorliegen.
fn crypto_banner<'a>(
    ui: Ui<'a>,
    window: window::Id,
    c: &'a Composer,
    plan: &crate::app::compose_crypto::CryptoPlan,
) -> Option<Element<'a, Message>> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ComposeMsg| Message::Compose(window, m);
    let method = plan.method?;
    let action = |label: &str, m: Option<ComposeMsg>, primary: bool| {
        let b = button(ui.text(
            label.to_owned(),
            scale.list_unread,
            if primary { p.warning_text } else { p.text },
        ))
        .padding([ui.gap(1), ui.gap(3)])
        .on_press_maybe(m.map(msg));
        if primary {
            b.style(style::secondary_button(p, t.radius.medium))
        } else {
            b.style(style::flat_button(p, t.radius.medium))
        }
    };
    let line = |icon: Icon, color: Color, text: String| {
        row![
            ui.icon(icon, t.size.icon_regular, color),
            container(ui.text(text, scale.list, color)).width(Length::Fill),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center)
    };
    let card = |content: iced::widget::Column<'a, Message>, background: Color| {
        container(content)
            .padding([ui.gap(2), ui.gap(3)])
            .width(Length::Fill)
            .style(style::card(background, background, t.radius.medium))
            .into()
    };
    if c.draft.encrypt && !plan.missing.is_empty() {
        // Namen wie auf den Chips.
        let names: Vec<String> = plan
            .missing
            .iter()
            .map(|m| {
                c.draft
                    .recipients
                    .iter()
                    .flatten()
                    .find(|chip| compose::chip_address(chip).as_deref() == Some(m.as_str()))
                    .map(|chip| compose::chip_parts(chip).0)
                    .unwrap_or_else(|| m.clone())
            })
            .collect();
        let text = franko_core::i18n::trf(
            "Für {names} liegt kein {method}-Schlüssel vor. Verschlüsselt werden kann erst, wenn \
             für alle Empfänger ein Schlüssel da ist.",
            &[
                ("names", &names.join(", ")),
                ("method", &crate::crypto::method_name(method)),
            ],
        );
        let mut row_ = line(Icon::Info, p.warning_text, text);
        if method == franko_crypto::Method::OpenPgp {
            row_ = row_.push(if c.lookup_busy {
                action(tr(LOOKUP_BUSY), None, true)
            } else {
                action(tr(LOOKUP_BUTTON), Some(ComposeMsg::LookupKeys), true)
            });
        }
        if plan.can_sign() {
            row_ = row_.push(action(tr(SIGN_ONLY), Some(ComposeMsg::SignOnly), false));
        }
        let mut col = column![row_].spacing(ui.gap(1));
        // Mitgeschickte Schlüssel gleich hier übernehmen (ADR 0023).
        for (email, fpr) in &plan.offered {
            let name = c
                .draft
                .recipients
                .iter()
                .flatten()
                .find(|chip| compose::chip_address(chip).as_deref() == Some(email.as_str()))
                .map(|chip| compose::chip_parts(chip).0)
                .unwrap_or_else(|| email.clone());
            col = col.push(
                row![
                    ui.icon(Icon::KeyRound, t.size.icon_small, p.text_secondary),
                    container(ui.text(
                        franko_core::i18n::trf(
                            "{name} hat einen Schlüssel mitgeschickt: {fingerprint}",
                            &[
                                ("name", &name),
                                ("fingerprint", &franko_crypto::grouped_fingerprint(fpr)),
                            ],
                        ),
                        scale.meta,
                        p.text,
                    ))
                    .width(Length::Fill),
                    action(
                        tr(OFFER_ACCEPT),
                        Some(ComposeMsg::AcceptOffer(email.clone(), fpr.clone())),
                        true,
                    ),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            );
        }
        if let Some(note) = &c.lookup_note {
            col = col.push(ui.text(note.as_str(), scale.meta, p.text_secondary));
        }
        return Some(card(col, p.warning_background));
    }
    if !c.draft.encrypt && !c.draft.encrypt_decided && plan.can_encrypt() {
        let row_ = line(
            Icon::Lock,
            p.accent_text,
            tr("Für alle Empfänger liegen Schlüssel vor – verschlüsselt senden?").to_owned(),
        )
        .push(action(
            tr(ENCRYPT),
            Some(ComposeMsg::SuggestEncrypt(true)),
            true,
        ))
        .push(action(
            tr(NOT_NOW),
            Some(ComposeMsg::SuggestEncrypt(false)),
            false,
        ));
        return Some(card(column![row_], p.selection));
    }
    // Eigener OpenPGP-Schlüssel läuft bald ab (30 Tage vorher, M17 Teil C); ein Ergebnis der
    // Schlüsselsuche steht darunter, statt den Hinweis zu verdrängen.
    if let Some(own) = &plan.own
        && own.key.method == franko_crypto::Method::OpenPgp
        && (c.draft.sign || c.draft.encrypt)
        && let Some(expires) = own.expires
        && own.expires_soon_at(jiff::Timestamp::now().as_second())
    {
        let date = crate::dates::day_month_year(
            franko_core::i18n::current(),
            &crate::dates::fixed(expires),
        );
        let row_ = line(
            Icon::Clock,
            p.warning_text,
            franko_core::i18n::trf(
                "Dein Schlüssel läuft am {date} ab. Verlängere ihn, damit andere dir weiter \
                verschlüsselt schreiben können.",
                &[("date", &date)],
            ),
        )
        .push(
            button(ui.text(
                tr(crate::ui::keys_page::EXTEND).to_owned(),
                scale.list_unread,
                p.warning_text,
            ))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(Message::OpenKeysPage)
            .style(style::secondary_button(p, t.radius.medium)),
        );
        let mut col = column![row_].spacing(ui.gap(2));
        if let Some(note) = &c.lookup_note {
            col = col.push(ui.text(note.as_str(), scale.meta, p.text_secondary));
        }
        return Some(card(col, p.warning_background));
    }
    if let Some(note) = &c.lookup_note {
        return Some(ui.text(note.as_str(), scale.meta, p.text_secondary).into());
    }
    None
}

fn banner<'a>(ui: Ui<'a>, text: String, action: Option<Message>) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let mut line = row![
        ui.icon(Icon::TriangleAlert, t.size.icon_regular, p.warning_text),
        container(ui.text(text, scale.list, p.warning_text)).width(Length::Fill),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    if let Some(action) = action {
        line = line.push(
            button(ui.text(tr(SEND_ANYWAY), scale.list_unread, p.warning_text))
                .padding([ui.gap(1), ui.gap(3)])
                .on_press(action)
                .style(style::secondary_button(p, t.radius.medium)),
        );
    }
    container(line)
        .padding([ui.gap(2), ui.gap(3)])
        .width(Length::Fill)
        .style(style::card(
            p.warning_background,
            p.warning_background,
            t.radius.medium,
        ))
        .into()
}

/// Rückfrage beim Schließen eines Fensters mit Inhalt.
fn close_dialog<'a>(ui: Ui<'a>, window: window::Id) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let choice = move |c: CloseChoice| Message::Compose(window, ComposeMsg::Close(c));
    let buttons = row![
        button(ui.text(tr(DISCARD), scale.list, p.danger))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(choice(CloseChoice::Discard))
            .style(style::flat_button(p, t.radius.medium)),
        Space::new().width(Length::Fill),
        button(ui.text(tr(CONTINUE), scale.list, p.text))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(choice(CloseChoice::Cancel))
            .style(style::secondary_button(p, t.radius.medium)),
        button(ui.text(tr(KEEP), scale.list_unread, p.on_accent))
            .padding([ui.gap(1), ui.gap(3)])
            .on_press(choice(CloseChoice::Keep))
            .style(style::primary_button(p, t.radius.medium)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    let dialog = container(
        column![
            ui.text(tr(CLOSE_TITLE), scale.section, p.text),
            ui.text(tr(CLOSE_TEXT), scale.list, p.text_secondary),
            buttons,
        ]
        .spacing(ui.gap(3)),
    )
    .padding(ui.gap(4))
    .max_width(480)
    .style(style::card(p.background, p.border, t.radius.large));
    opaque(
        center(dialog).style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(Color {
                a: 0.35,
                ..Color::BLACK
            })),
            ..container::Style::default()
        }),
    )
}
