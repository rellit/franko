//! Eine Mail anzeigen – in der Vorschau und im eigenen Fenster: Kopf, Anhänge, Text mit farbigen
//! Zitatebenen und Links, eingebettete Mails, „Details“ und „Quelltext“, Statuszeile.
//!
//! Text lässt sich überall markieren und kopieren (B11): Betreff, Kopf, Mailtext, Details und
//! Quelltext über [`MailText`], die HTML-Fassung über den Render-Thread. Ein Rechtsklick auf eine
//! Auswahl öffnet das Menü „Kopieren“.

use franko_core::i18n::{tr, trf};
use iced::widget::{Space, button, column, container, mouse_area, row, scrollable};
use iced::{Alignment, Color, Element, Font, Length, Point};
use jiff::ZonedDateTime;

use super::html_view::{self, HtmlView};
use super::mail_text::{Bar, MailText, Span};
use super::menu_button::{ContextMenu, MenuButton};
use super::{Ui, style};
use crate::app::{HtmlMsg, Message, Pane, ReaderMsg, Release};
use crate::dates;
use crate::icons::Icon;
use crate::reader::{
    Block, Format, Loaded, MailState, ReadView, Reader, THUMB_SIZE, has_thumbnail, human_size,
};

/// Texte (auch für Tests).
pub const MORE: &str = "Weitere Ansichten";
pub const SHOW_DETAILS: &str = "Details anzeigen";
pub const HIDE_DETAILS: &str = "Details ausblenden";
pub const SHOW_SOURCE: &str = "Quelltext anzeigen";
pub const HIDE_SOURCE: &str = "Quelltext ausblenden";
pub const SHOW_HTML: &str = "Als HTML anzeigen";
pub const SHOW_TEXT: &str = "Als Text anzeigen";
pub const SAVE_SOURCE: &str = "Als Datei speichern";
pub const SAVE_ALL: &str = "Alle speichern";
/// Beschriftung der zusammengefassten Anhangleiste.
pub const ATTACHMENTS: &str = "{n} Anhänge";
/// Bis zu so vielen Anhängen stehen sie nebeneinander, darüber in einer Liste zum Aufklappen.
pub const ATTACHMENTS_IN_ROW: usize = 2;
/// Id des Knopfs, der die Liste der Anhänge aufklappt (Tests).
pub const ATTACHMENTS_BUTTON: &str = "anhaenge";
/// Breite der aufgeklappten Liste.
const FILES_WIDTH: f32 = 380.0;
/// Ab so vielen Anhängen rollt die Liste.
const FILES_SCROLL: usize = 8;
pub const PREVIOUS: &str = "Vorherige Mail";
pub const NEXT: &str = "Nächste Mail";
pub const OPEN_IN_WINDOW: &str = "Im eigenen Fenster öffnen";
pub const ADD_CONTACT: &str = "Absender zu Kontakten hinzufügen";
pub const FETCHING: &str = "Inhalt wird vom Server geladen …";
pub const MISSING: &str = "Diese Mail gibt es auf dem Server nicht mehr.";
pub const BLOCKED: &str = "Externe Inhalte wurden blockiert.";
pub const LOAD_ONCE: &str = "Einmal laden";
pub const ALWAYS_SENDER: &str = "Immer für diesen Absender";
pub const ALWAYS_DOMAIN: &str = "Immer für diese Domain";
pub const LOADING_EXTERNAL: &str = "Externe Inhalte werden geladen …";
pub const HTML_FAILED: &str = "Die HTML-Fassung lässt sich nicht darstellen; hier die Textfassung.";
pub const NO_SUBJECT: &str = "(kein Betreff)";
pub const LOADING: &str = "Wird geladen …";
pub const COPY: &str = "Kopieren";

/// Breite des Menüs „Kopieren“.
const COPY_MENU_WIDTH: f32 = 180.0;

/// Markierbarer Teil der Mail-Ansicht (wo das Menü „Kopieren“ erscheint).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Subject,
    From,
    Meta,
    Body,
    /// Kopf bzw. Text einer eingebetteten Mail.
    EmbeddedHead(usize),
    Embedded(usize),
    /// Wert einer Kopfzeile in „Details“.
    Header(usize),
    Source,
    Html,
}

/// Offenes Menü „Kopieren“ über einer Auswahl: wo, an welcher Stelle (im Teil) und was.
#[derive(Debug, Clone, PartialEq)]
pub struct TextMenu {
    pub pane: Pane,
    /// Mail (im Verlauf: die Mail bzw. für den Betreff die Konversation).
    pub mail: i64,
    pub part: Part,
    pub at: Point,
    pub text: String,
}

/// Ort eines markierbaren Teils.
#[derive(Debug, Clone, Copy)]
struct Place {
    pane: Pane,
    mail: i64,
    part: Part,
}

/// Markierbarer Text in einer Stufe der Schriftskala.
fn mail_text<'a>(
    ui: Ui<'a>,
    scale: crate::theme::TextStyle,
    color: Color,
) -> MailText<'a, Message> {
    MailText::new(
        scale.size,
        style::font_for_weight(scale.weight),
        color,
        ui.p.selection,
        Message::Copy,
    )
}

/// Markierbarer Text mit Primärauswahl (Linux) und Menü „Kopieren“.
fn copyable<'a>(
    ui: Ui<'a>,
    text: MailText<'a, Message>,
    place: Place,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    let Place { pane, mail, part } = place;
    let text = text
        .on_select(Message::CopyPrimary)
        .on_menu(move |at, text| {
            Message::TextMenu(Some(TextMenu {
                pane,
                mail,
                part,
                at,
                text,
            }))
        });
    with_copy_menu(ui, text, place, menu)
}

/// Menü „Kopieren“ um ein Element, offen, wenn es zu diesem Ort gehört.
fn with_copy_menu<'a>(
    ui: Ui<'a>,
    content: impl Into<Element<'a, Message>>,
    place: Place,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    let open =
        menu.filter(|m| m.pane == place.pane && m.mail == place.mail && m.part == place.part);
    let (card, at) = match open {
        Some(m) => (
            super::main_window::menu_card(
                ui,
                vec![(
                    Icon::Copy,
                    tr(COPY).to_owned(),
                    Some(Message::Copy(m.text.clone())),
                )],
            ),
            m.at,
        ),
        None => (Space::new().into(), Point::ORIGIN),
    };
    ContextMenu::new(content, card, open.is_some(), Message::TextMenu(None))
        .width(COPY_MENU_WIDTH)
        .at(at)
        .into()
}

/// Was die Ansicht außer der Mail braucht.
pub struct MailCtx<'a> {
    /// Name und Farbe des Kontos.
    pub account: Option<(&'a str, Color)>,
    pub now: ZonedDateTime,
    /// Nur im eigenen Fenster: gibt es eine vorige bzw. nächste Mail?
    pub nav: Option<(bool, bool)>,
    /// Text in fester Zeichenbreite (Einstellung).
    pub monospace: bool,
    /// Suchbegriffe zum Hervorheben (M09; leer: keine).
    pub needles: &'a [String],
    /// Eigene Kontakte (für „Absender zu Kontakten hinzufügen“).
    pub contacts: Option<&'a franko_core::contacts::AddressBook>,
    /// Offenes Menü „Kopieren“ (irgendwo; gezeigt wird es nur am passenden Ort).
    pub menu: Option<&'a TextMenu>,
}

/// Scroll-ID des Inhalts.
pub fn scroll_id(pane: Pane) -> String {
    match pane {
        Pane::Preview => "vorschau-inhalt".to_owned(),
        Pane::Window(id) => format!("fenster-inhalt-{id:?}"),
    }
}

/// Farbe einer Zitatebene (1, 2, 3, dann wieder von vorn).
pub fn quote_color(ui: Ui<'_>, depth: u8) -> Color {
    let levels = match ui.p.mode {
        franko_core::settings::Mode::Light => &ui.t.color.quote_levels.light,
        franko_core::settings::Mode::Dark => &ui.t.color.quote_levels.dark,
    };
    if depth == 0 || levels.is_empty() {
        return ui.p.text;
    }
    let index = (usize::from(depth) - 1) % levels.len();
    crate::theme::parse_hex("color.quoteLevels", &levels[index]).unwrap_or(ui.p.text_secondary)
}

pub fn view<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    ctx: MailCtx<'a>,
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let loaded = reader.loaded();

    let subject = loaded
        .and_then(|l| l.mail.subject.clone())
        .or_else(|| reader.summary.as_ref().map(|s| s.subject_text.clone()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| tr(NO_SUBJECT).to_owned());
    let place = |part: Part| Place {
        pane,
        mail: reader.id,
        part,
    };
    let marks = franko_store::search::highlight(&subject, ctx.needles);
    let subject = mail_text(ui, scale.preview_subject, p.text)
        .text(subject)
        .mark(&marks, p.warning_background);
    let mut title = row![copyable(ui, subject, place(Part::Subject), ctx.menu)]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);
    if let Some((name, color)) = ctx.account {
        let dot = container(Space::new())
            .width(8)
            .height(8)
            .style(style::card(color, color, 4.0));
        title = title.push(
            container(
                row![dot, ui.text(name, scale.meta, p.text_secondary)]
                    .spacing(ui.gap(1))
                    .align_y(Alignment::Center),
            )
            .padding([ui.gap(0), ui.gap(2)])
            .style(style::card(p.background, p.border, 999.0)),
        );
    }

    let mut content = column![title, head(ui, reader, &ctx, pane)].spacing(ui.gap(3));
    if let Some(l) = loaded
        && let Some(panel) = super::crypto_view::panel(ui, reader, l, pane)
    {
        content = content.push(panel);
    }
    match &reader.state {
        MailState::Ready(l) if l.hides_content() => {}
        MailState::Ready(l) => {
            let html = reader.view == ReadView::Text && showing_html(reader, l);
            if l.mail
                .attachments
                .iter()
                .enumerate()
                .any(|(i, _)| !html || !l.is_embedded_image(i))
            {
                content = content.push(attachments(ui, reader, l, pane, html));
            }
            content = match reader.view {
                ReadView::Text if html => content.push(html_body(ui, reader, pane, ctx.menu)),
                ReadView::Text => {
                    if reader.format == Format::Html && reader.html.error.is_some() {
                        content =
                            content.push(ui.text(tr(HTML_FAILED), scale.meta, p.text_tertiary));
                    }
                    content.push(body(ui, l, reader, pane, &ctx))
                }
                ReadView::Details => content.push(details(ui, l, pane, reader.id, ctx.menu)),
                ReadView::Source => content.push(source(ui, l, pane, reader.id, ctx.menu)),
            };
        }
        MailState::Loading => {
            content = content.push(ui.text(tr(LOADING), scale.meta, p.text_tertiary));
        }
        MailState::Fetching => {
            content = content.push(ui.text(tr(FETCHING), scale.meta, p.text_tertiary));
        }
        MailState::Missing => {
            content = content.push(ui.text(tr(MISSING), scale.meta, p.warning_text));
        }
        MailState::Failed(e) => {
            content = content.push(ui.text(unreadable(e), scale.meta, p.warning_text));
        }
    }

    let mut outer = column![];
    if let Some((has_prev, has_next)) = ctx.nav {
        let nav = move |icon: Icon, label: &'static str, enabled: bool, m: ReaderMsg| {
            let color = if enabled { p.text_secondary } else { p.border };
            let b = button(
                row![
                    ui.icon(icon, t.size.icon_regular, color),
                    ui.text(tr(label), scale.list, color)
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .style(style::flat_button(p, t.radius.small));
            if enabled { b.on_press(msg(m)) } else { b }
        };
        outer = outer.push(
            container(
                row![
                    nav(Icon::ChevronUp, PREVIOUS, has_prev, ReaderMsg::Previous),
                    nav(Icon::ChevronDown, NEXT, has_next, ReaderMsg::Next),
                    Space::new().width(Length::Fill),
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([0.0, ui.gap(3)])
            .center_y(t.size.toolbar_height),
        );
        outer = outer.push(ui.hline());
    }
    outer = outer.push(
        ui.grip(
            scrollable(container(content).padding([ui.gap(4), ui.gap(5)]))
                .id(scroll_id(pane))
                .height(Length::Fill),
        ),
    );
    let status = reader.hover.as_deref().or(reader.note.as_deref());
    if let Some(status) = status {
        outer = outer.push(ui.hline());
        outer = outer.push(
            container(ui.text(status, scale.meta, p.text_secondary))
                .padding([ui.gap(1), ui.gap(3)])
                .width(Length::Fill)
                .style(style::surface(p.sidebar, p.text)),
        );
    }
    outer.height(Length::Fill).into()
}

/// Id des „…“-Knopfs im Kopf (Tests).
pub fn menu_id(pane: Pane) -> String {
    match pane {
        Pane::Preview => "vorschau-menue".to_owned(),
        Pane::Window(id) => format!("fenster-menue-{id:?}"),
    }
}

/// Einträge des „…“-Menüs: HTML/Text, Details, Quelltext, im eigenen Fenster öffnen. Jeder
/// Eintrag schaltet um; die Beschriftung sagt, was ein Klick bewirkt (deutsch; übersetzt wird
/// beim Anzeigen).
pub fn menu_items(reader: &Reader, pane: Pane) -> Vec<(Icon, &'static str, Message)> {
    let mut items = Vec::new();
    if reader.loaded().is_some_and(|l| l.mail.html.is_some()) {
        items.push(match reader.format {
            Format::Html => (
                Icon::List,
                SHOW_TEXT,
                Message::Html(pane, HtmlMsg::Format(Format::Text)),
            ),
            Format::Text => (
                Icon::Eye,
                SHOW_HTML,
                Message::Html(pane, HtmlMsg::Format(Format::Html)),
            ),
        });
    }
    let toggle = |view: ReadView| {
        let target = if reader.view == view {
            ReadView::Text
        } else {
            view
        };
        Message::Reader(pane, ReaderMsg::View(target))
    };
    let details = if reader.view == ReadView::Details {
        HIDE_DETAILS
    } else {
        SHOW_DETAILS
    };
    items.push((Icon::ReceiptText, details, toggle(ReadView::Details)));
    let source = if reader.view == ReadView::Source {
        HIDE_SOURCE
    } else {
        SHOW_SOURCE
    };
    items.push((Icon::Code, source, toggle(ReadView::Source)));
    if pane == Pane::Preview {
        items.push((
            Icon::ExternalLink,
            OPEN_IN_WINDOW,
            Message::OpenWindow(reader.id),
        ));
    }
    items
}

/// Kopf: Absender, Empfänger, Datum; dahinter ein unauffälliges „…“ mit den Ansichten.
fn head<'a>(ui: Ui<'a>, reader: &'a Reader, ctx: &MailCtx<'a>, pane: Pane) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let loaded = reader.loaded();
    let summary = reader.summary.as_ref();

    let (from_name, from_addr) = match loaded.and_then(|l| l.mail.from.first()) {
        Some(m) => (m.short().to_owned(), m.email.clone()),
        None => (
            summary.map(|s| s.from_text.clone()).unwrap_or_default(),
            None,
        ),
    };
    let place = |part: Part| Place {
        pane,
        mail: reader.id,
        part,
    };
    let mut spans = vec![
        Span::new(from_name)
            .size(scale.list_unread.size)
            .font(style::font_for_weight(scale.list_unread.weight))
            .color(p.text),
    ];
    if let Some(addr) = from_addr {
        spans.push(
            Span::new(format!(" <{addr}>"))
                .size(scale.list.size)
                .font(style::font_for_weight(scale.list.weight))
                .color(p.text_tertiary),
        );
    }
    let from = mail_text(ui, scale.list_unread, p.text)
        .spans(spans)
        .wrapping(iced::widget::text::Wrapping::None);

    let mut meta = Vec::new();
    if let Some(l) = loaded {
        if !l.mail.to.is_empty() {
            meta.push(to_line(&l.mail.to));
        }
        if !l.mail.cc.is_empty() {
            meta.push(format!("Cc {}", franko_mime::join_full(&l.mail.cc)));
        }
    }
    let date = loaded
        .and_then(|l| l.mail.date)
        .or_else(|| summary.and_then(|s| s.internal_date));
    if let Some(d) = date {
        meta.push(dates::full_date(d, &ctx.now));
    }

    let mut items: Vec<_> = menu_items(reader, pane)
        .into_iter()
        .map(|(icon, label, message)| (icon, tr(label).to_owned(), Some(message)))
        .collect();
    if let (Some(book), Some(sender)) = (ctx.contacts, loaded.and_then(|l| l.mail.from.first()))
        && let Some(email) = sender.email.clone()
        && book.find(&email).is_none()
    {
        items.push((
            Icon::UserPlus,
            tr(ADD_CONTACT).to_owned(),
            Some(Message::Contacts(
                crate::app::contacts::ContactsMsg::AddSender {
                    name: sender.name.clone().unwrap_or_default(),
                    email,
                },
            )),
        ));
    }
    let more = MenuButton::new(
        ui.tip(
            container(ui.icon(Icon::Ellipsis, t.size.icon_regular, p.text_tertiary))
                .padding(ui.gap(1)),
            tr(MORE),
        ),
        super::main_window::menu_card(ui, items),
        reader.menu,
        move |open| msg(ReaderMsg::Menu(open)),
    )
    .width(240.0)
    .hover(p.field, t.radius.small)
    .id(menu_id(pane));

    let meta = mail_text(ui, scale.meta, p.text_secondary).text(meta.join(" · "));
    let who = column![
        // Lange Namen und Adressen werden abgeschnitten, statt in das „…“ zu laufen.
        super::main_window::clipped(copyable(ui, from, place(Part::From), ctx.menu)),
        copyable(ui, meta, place(Part::Meta), ctx.menu),
    ]
    .spacing(ui.gap(0))
    .width(Length::Fill);
    let mut line = row![who].spacing(ui.gap(2)).align_y(Alignment::Start);
    if let Some(chips) = loaded
        .and_then(|l| super::crypto_view::chips(ui, l, Message::Reader(pane, ReaderMsg::Seal)))
    {
        line = line.push(chips);
    }
    container(line.push(more))
        .padding([ui.gap(3), ui.gap(4)])
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.large))
        .into()
}

/// Wird die HTML-Fassung gezeigt (gewählt, vorhanden, nicht gescheitert)?
pub fn showing_html(reader: &Reader, l: &Loaded) -> bool {
    reader.format == Format::Html && l.mail.html.is_some() && reader.html.error.is_none()
}

/// HTML-Fassung: Hinweisleiste für blockierte Inhalte, dann die Kacheln.
fn html_body<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    pane: Pane,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let html = &reader.html;
    let mut col = column![].spacing(ui.gap(3));
    if html.blocked() {
        let action = move |label: &'static str, release: Release| {
            button(ui.text(tr(label), scale.meta, p.accent_text))
                .padding([ui.gap(0), ui.gap(2)])
                .on_press(Message::Html(pane, HtmlMsg::Release(release)))
                .style(style::flat_button(p, t.radius.small))
        };
        col = col.push(
            container(
                row![
                    row![
                        ui.icon(Icon::ShieldCheck, t.size.icon_regular, p.text_secondary),
                        ui.text(tr(BLOCKED), scale.meta, p.text)
                            .wrapping(iced::widget::text::Wrapping::None),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                    action(LOAD_ONCE, Release::Once),
                    action(ALWAYS_SENDER, Release::Sender),
                    action(ALWAYS_DOMAIN, Release::Domain),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center)
                .wrap()
                .vertical_spacing(ui.gap(1)),
            )
            .padding([ui.gap(1), ui.gap(3)])
            .width(Length::Fill)
            .style(style::card(p.notice, p.border_soft, t.radius.medium)),
        );
    } else if html.fetching {
        col = col.push(ui.text(tr(LOADING_EXTERNAL), scale.meta, p.text_tertiary));
    }
    let (height, width) = html
        .layout
        .as_ref()
        .map_or((240.0, 0.0), |l| (l.height, l.content_width));
    let view = HtmlView::new(
        height,
        width,
        reader.id,
        html_view::Known {
            width: html.width,
            range: html.range,
        },
        &html.tiles,
        reader.hover.is_some(),
        html.selected.is_some(),
        // Das „Papier“ der Mail: HTML-Mails sind für hellen Grund gestaltet.
        Color::WHITE,
        p.border_soft,
        ui.grip_colors(),
        move |w| Message::Html(pane, HtmlMsg::Width(w)),
        move |first, last| Message::Html(pane, HtmlMsg::Visible(first, last)),
        move |at| Message::Html(pane, HtmlMsg::Pointer(at)),
        move |at| Message::Html(pane, HtmlMsg::Click(at)),
        move |pick| Message::Html(pane, HtmlMsg::Pick(pick)),
    );
    let place = Place {
        pane,
        mail: reader.id,
        part: Part::Html,
    };
    col.push(with_copy_menu(ui, view, place, menu)).into()
}

/// Ab drei Anhängen: ein Knopf mit Anzahl und Gesamtgröße, darunter aufgeklappt die Anhänge
/// untereinander – je Zeile öffnen oder speichern.
fn attachment_menu<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    files: Vec<(usize, &'a franko_mime::Attachment)>,
    pane: Pane,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let count = files.len();
    let total = files.iter().map(|(_, a)| a.data.len()).sum();
    let face = container(
        row![
            ui.icon(Icon::Paperclip, t.size.icon_small, p.text_secondary),
            ui.text(trf(ATTACHMENTS, &[("n", &count)]), scale.list, p.text),
            ui.text(human_size(total), scale.meta, p.text_tertiary),
            ui.icon(Icon::ChevronDown, t.size.icon_small, p.text_secondary),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1), ui.gap(2)])
    .style(style::card(Color::TRANSPARENT, p.border, t.radius.medium));

    // Die Bilder sind hier kleiner als in der Leiste; der Platz ist für alle Zeilen gleich.
    let (width, height) = (THUMB_SIZE.0 / 3.0, THUMB_SIZE.1 / 3.0);
    let mut list = column![].spacing(2);
    for (i, a) in files {
        let icon = if has_thumbnail(a) {
            Icon::Image
        } else {
            Icon::Paperclip
        };
        let picture: Element<'a, Message> = match reader.thumbs.get(&i) {
            Some(handle) => iced::widget::image(handle.clone())
                .content_fit(iced::ContentFit::ScaleDown)
                .width(width)
                .height(height)
                .into(),
            None => container(ui.icon(icon, t.size.icon_regular, p.text_secondary))
                .center_x(width)
                .center_y(height)
                .into(),
        };
        let open = button(
            row![
                picture,
                // Lange Namen brechen um, statt abgeschnitten zu werden.
                ui.text(a.name.as_str(), scale.list, p.text)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
                ui.text(human_size(a.data.len()), scale.meta, p.text_tertiary),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([ui.gap(1), ui.gap(2)])
        .on_press(msg(ReaderMsg::OpenAttachment(i)))
        .style(style::flat_button(p, t.radius.small));
        let save = button(ui.icon(Icon::Download, t.size.icon_small, p.text_secondary))
            .padding(ui.gap(1))
            .on_press(msg(ReaderMsg::SaveAttachment(i)))
            .style(style::flat_button(p, t.radius.small));
        list = list.push(row![open, save].spacing(2).align_y(Alignment::Center));
    }
    let list: Element<'a, Message> = if count > FILES_SCROLL {
        container(ui.grip(iced::widget::scrollable(list).width(Length::Fill)))
            .max_height((height + 2.0 * ui.gap(1) + 2.0) * FILES_SCROLL as f32)
            .into()
    } else {
        list.into()
    };
    let card = container(list)
        .padding(ui.gap(1))
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.medium));
    MenuButton::new(face, card, reader.files, move |open| {
        msg(ReaderMsg::Files(open))
    })
    .width(FILES_WIDTH)
    .hover(p.field, t.radius.medium)
    .left()
    .id(ATTACHMENTS_BUTTON)
    .into()
}

fn attachments<'a>(
    ui: Ui<'a>,
    reader: &'a Reader,
    l: &'a Loaded,
    pane: Pane,
    html: bool,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let msg = move |m: ReaderMsg| Message::Reader(pane, m);
    let mut bar = row![].spacing(ui.gap(2)).align_y(Alignment::Center);
    // In der HTML-Fassung sichtbare Bilder nicht doppelt als Anhang zeigen.
    let shown: Vec<_> = l
        .mail
        .attachments
        .iter()
        .enumerate()
        .filter(|(i, _)| !(html && l.is_embedded_image(*i)))
        .collect();
    let (in_row, in_menu) = if shown.len() > ATTACHMENTS_IN_ROW {
        (Vec::new(), shown)
    } else {
        (shown, Vec::new())
    };
    if !in_menu.is_empty() {
        bar = bar.push(attachment_menu(ui, reader, in_menu, pane));
    }
    for (i, a) in in_row {
        let size = ui.text(human_size(a.data.len()), scale.meta, p.text_tertiary);
        let face: Element<'a, Message> = if has_thumbnail(a) {
            // Der Platz steht von Anfang an fest, damit beim Eintreffen nichts springt.
            let (width, height) = THUMB_SIZE;
            let picture: Element<'a, Message> = match reader.thumbs.get(&i) {
                Some(handle) => iced::widget::image(handle.clone())
                    .content_fit(iced::ContentFit::ScaleDown)
                    .width(width)
                    .height(height)
                    .into(),
                None => container(ui.icon(Icon::Image, t.size.icon_regular, p.text_tertiary))
                    .center_x(width)
                    .center_y(height)
                    .into(),
            };
            let name = ui
                .text(a.name.as_str(), scale.meta, p.text)
                .wrapping(iced::widget::text::Wrapping::None);
            column![
                picture,
                row![super::main_window::clipped(name), size]
                    .spacing(ui.gap(1))
                    .width(width)
                    .align_y(Alignment::Center),
            ]
            .spacing(ui.gap(1))
            .into()
        } else {
            row![
                ui.icon(Icon::Paperclip, t.size.icon_small, p.text_secondary),
                ui.text(a.name.as_str(), scale.list, p.text),
                size,
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center)
            .into()
        };
        let open = button(face)
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(msg(ReaderMsg::OpenAttachment(i)))
            .style(style::secondary_button(p, t.radius.medium));
        let save = ui.tip(
            button(ui.icon(Icon::Download, t.size.icon_small, p.text_secondary))
                .padding(ui.gap(1))
                .on_press(msg(ReaderMsg::SaveAttachment(i)))
                .style(style::flat_button(p, t.radius.small)),
            tr("Speichern unter …"),
        );
        // Der Name ist unter dem Bild gekürzt; ganz steht er im Hinweis.
        let open: Element<'a, Message> = if has_thumbnail(a) {
            ui.tip(open, a.name.as_str())
        } else {
            open.into()
        };
        bar = bar.push(row![open, save].spacing(2).align_y(Alignment::Center));
    }
    if l.mail.attachments.len() > 1 {
        bar = bar.push(
            button(
                row![
                    ui.icon(Icon::Download, t.size.icon_small, p.accent_text),
                    ui.text(tr(SAVE_ALL), scale.list, p.accent_text),
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(msg(ReaderMsg::SaveAll))
            .style(style::flat_button(p, t.radius.small)),
        );
    }
    bar.wrap().vertical_spacing(ui.gap(1)).into()
}

/// Textblöcke einer angezeigten Mail (Statuszeile der Ansicht für Linkziele).
fn blocks<'a>(
    ui: Ui<'a>,
    blocks: &'a [Block],
    pane: Pane,
    monospace: bool,
    needles: &[String],
) -> MailText<'a, Message> {
    text_blocks(ui, blocks, monospace, needles, move |target| {
        Message::Reader(pane, ReaderMsg::Hover(target))
    })
}

/// Textblöcke als ein markierbarer Text: Ebene 0 normal, Zitate mit farbigem Balken und Text in
/// der Ebenenfarbe, Links, Suchtreffer (M09).
fn text_blocks<'a>(
    ui: Ui<'a>,
    blocks: &'a [Block],
    monospace: bool,
    needles: &[String],
    hover: impl Fn(Option<String>) -> Message + 'a,
) -> MailText<'a, Message> {
    let p = ui.p;
    let scale = ui.t.typography.scale.mail_body;
    let font = if monospace {
        Font::MONOSPACE
    } else {
        style::font_for_weight(scale.weight)
    };
    let mut text = MailText::new(scale.size, font, p.text, p.selection, Message::Copy)
        .link_color(p.accent_text)
        .spacing(ui.gap(2))
        .links(Message::OpenLink, hover);
    for block in blocks {
        let color = quote_color(ui, block.depth);
        text = text.linked(&block.spans);
        text = if block.depth == 0 {
            text.quote(color, 0.0, 0.0, None)
        } else {
            let indent = ui.gap(2) * f32::from(block.depth - 1);
            let bar = Bar {
                x: indent,
                width: 3.0,
                color,
            };
            text.quote(color, indent + 3.0 + ui.gap(2), ui.gap(2), Some(bar))
        };
        if !needles.is_empty() {
            let plain: String = block.spans.iter().map(|(t, _)| t.as_str()).collect();
            text = text.mark(
                &franko_store::search::highlight(&plain, needles),
                p.warning_background,
            );
        }
    }
    text
}

fn body<'a>(
    ui: Ui<'a>,
    l: &'a Loaded,
    reader: &'a Reader,
    pane: Pane,
    ctx: &MailCtx<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let place = |part: Part| Place {
        pane,
        mail: reader.id,
        part,
    };
    let text = blocks(ui, &l.body, pane, ctx.monospace, ctx.needles);
    let mut col = column![copyable(ui, text, place(Part::Body), ctx.menu)].spacing(ui.gap(4));
    for (i, embedded) in l.mail.embedded.iter().enumerate() {
        let open = reader.expanded.contains(&i);
        let mail = &embedded.mail;
        let label = trf(
            "Weitergeleitete Nachricht: {subject} · {from}",
            &[
                (
                    "subject",
                    &mail.subject.as_deref().unwrap_or(tr(NO_SUBJECT)),
                ),
                ("from", &franko_mime::join_short(&mail.from)),
            ],
        );
        let toggle = button(
            row![
                ui.icon(
                    if open {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    t.size.icon_small,
                    p.text_secondary
                ),
                ui.text(label, scale.list, p.text),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .padding([ui.gap(1), ui.gap(2)])
        .on_press(Message::Reader(pane, ReaderMsg::ToggleEmbedded(i)))
        .style(style::flat_button(p, t.radius.small));
        let mut card = column![toggle].spacing(ui.gap(2));
        if open {
            let mut head = Vec::new();
            head.push(trf(
                "Von: {who}",
                &[("who", &franko_mime::join_full(&mail.from))],
            ));
            if !mail.to.is_empty() {
                head.push(trf(
                    "An: {who}",
                    &[("who", &franko_mime::join_full(&mail.to))],
                ));
            }
            if let Some(d) = mail.date {
                head.push(trf(
                    "Datum: {date}",
                    &[("date", &dates::full_date(d, &ctx.now))],
                ));
            }
            card = card.push(
                container(
                    column![
                        copyable(
                            ui,
                            mail_text(ui, scale.meta, p.text_secondary).text(head.join("\n")),
                            place(Part::EmbeddedHead(i)),
                            ctx.menu,
                        ),
                        copyable(
                            ui,
                            blocks(
                                ui,
                                l.embedded.get(i).map_or(&[][..], Vec::as_slice),
                                pane,
                                ctx.monospace,
                                ctx.needles,
                            ),
                            place(Part::Embedded(i)),
                            ctx.menu,
                        ),
                    ]
                    .spacing(ui.gap(2)),
                )
                .padding([0.0, ui.gap(3)]),
            );
        }
        col = col.push(
            container(card)
                .padding(ui.gap(2))
                .width(Length::Fill)
                .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }
    col.into()
}

fn details<'a>(
    ui: Ui<'a>,
    l: &'a Loaded,
    pane: Pane,
    mail: i64,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let mut col = column![].spacing(ui.gap(1));
    for (i, (name, value)) in l.mail.headers.iter().enumerate() {
        let place = Place {
            pane,
            mail,
            part: Part::Header(i),
        };
        let value = mail_text(ui, scale.meta, p.text).text(value.as_str());
        col = col.push(
            row![
                ui.text(name.as_str(), scale.meta, p.text_tertiary)
                    .width(180)
                    .font(style::INTER_SEMIBOLD),
                copyable(ui, value, place, menu),
            ]
            .spacing(ui.gap(2)),
        );
    }
    col.into()
}

fn source<'a>(
    ui: Ui<'a>,
    l: &'a Loaded,
    pane: Pane,
    mail: i64,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let save = button(
        row![
            ui.icon(Icon::Download, t.size.icon_small, p.accent_text),
            ui.text(tr(SAVE_SOURCE), scale.list, p.accent_text),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1), ui.gap(2)])
    .on_press(Message::Reader(pane, ReaderMsg::SaveSource))
    .style(style::flat_button(p, t.radius.small));
    let mut col = column![save].spacing(ui.gap(2));
    if l.source_truncated {
        col = col.push(ui.text(
            trf(
                "Die Mail ist {size} groß; hier stehen nur die ersten {limit}. Die ganze Rohmail speicherst du als Datei.",
                &[
                    ("size", &human_size(l.raw.len())),
                    ("limit", &human_size(crate::reader::SOURCE_LIMIT)),
                ],
            ),
            scale.meta,
            p.warning_text,
        ));
    }
    let raw = MailText::new(
        scale.meta.size,
        Font::MONOSPACE,
        p.text,
        p.selection,
        Message::Copy,
    )
    .text(l.source.as_str());
    let place = Place {
        pane,
        mail,
        part: Part::Source,
    };
    col.push(copyable(ui, raw, place, menu)).into()
}

// ------------------------------------------------------------------------------------------------
// Verlauf einer Konversation (M06)

/// Scroll-ID des Verlaufs.
pub const CONVERSATION_SCROLL: &str = "vorschau-verlauf";

/// Anzahl der Mails im Kopf des Verlaufs.
pub fn message_count(n: usize) -> String {
    if n == 1 {
        tr("1 Nachricht").to_owned()
    } else {
        trf(
            "{n} Nachrichten",
            &[("n", &franko_core::i18n::number(n as u64))],
        )
    }
}

/// Empfängerzeile im Kopf: „an Anna, Bernd“.
fn to_line(to: &[franko_mime::Mailbox]) -> String {
    trf("an {who}", &[("who", &franko_mime::join_full(to))])
}

/// Meldung, wenn sich eine Mail nicht lesen lässt.
fn unreadable(error: &str) -> String {
    trf("Mail nicht lesbar: {error}", &[("error", &error)])
}

/// Erste Textzeile (für eingeklappte Mails im Verlauf).
pub fn snippet(l: &Loaded) -> String {
    if l.hides_content() {
        return tr(super::crypto_view::LOCKED_SNIPPET).to_owned();
    }
    let text: String = l
        .body
        .iter()
        .filter(|b| b.depth == 0)
        .flat_map(|b| b.spans.iter().map(|(t, _)| t.as_str()))
        .collect::<Vec<_>>()
        .join(" ");
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    line.chars().take(160).collect()
}

/// Kürzel für den Avatar („Markus Brandt“ → „MB“).
pub fn initials(name: &str) -> String {
    let mut out: String = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    if out.is_empty() {
        out.push('?');
    }
    out
}

fn avatar<'a>(ui: Ui<'a>, name: &str) -> Element<'a, Message> {
    let hash = name
        .bytes()
        .fold(0u32, |h, b| h.wrapping_mul(31).wrapping_add(u32::from(b)));
    let color = quote_color(ui, (hash % 6) as u8 + 1);
    let background = Color { a: 0.16, ..color };
    container(ui.text(initials(name), ui.t.typography.scale.meta, color))
        .center(32)
        .style(style::card(background, background, 16.0))
        .into()
}

/// Verlauf: alle Mails untereinander, älteste zuerst; eingeklappte Mails als eine Zeile.
pub fn conversation<'a>(
    ui: Ui<'a>,
    c: &'a crate::reader::Conversation,
    account: Option<(&'a str, Color)>,
    now: ZonedDateTime,
    menu: Option<&'a TextMenu>,
) -> Element<'a, Message> {
    use crate::app::ThreadMsg;
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let subject = if c.entry.subject.trim().is_empty() {
        tr(NO_SUBJECT).to_owned()
    } else {
        c.entry.subject.clone()
    };
    let count = message_count(c.entry.members.len());
    let chip_text = match account {
        Some((name, _)) => format!("{name} · {count}"),
        None => count,
    };
    let dot_color = account.map_or(p.text_tertiary, |(_, color)| color);
    let chip = container(
        row![
            container(Space::new())
                .width(8)
                .height(8)
                .style(style::card(dot_color, dot_color, 4.0)),
            ui.text(chip_text, scale.meta, p.text_secondary)
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(2)])
    .style(style::card(p.background, p.border, 999.0));
    let place = |mail: i64, part: Part| Place {
        pane: Pane::Preview,
        mail,
        part,
    };
    let subject = mail_text(ui, scale.preview_subject, p.text).text(subject);
    let title = row![
        copyable(ui, subject, place(c.key(), Part::Subject), menu),
        chip
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);

    let mut cards = column![title].spacing(ui.gap(3));
    for id in &c.entry.members {
        let Some(mail) = c.mails.get(id) else {
            continue;
        };
        let own = c.entry.own.contains(id);
        let loaded = match &mail.state {
            MailState::Ready(l) => Some(l),
            _ => None,
        };
        let sender = loaded
            .and_then(|l| l.mail.from.first())
            .map(|m| m.short().to_owned())
            .or_else(|| mail.summary.as_ref().map(|s| s.from_text.clone()))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| tr("(unbekannt)").to_owned());
        let name = if own {
            tr(super::main_window::ME_TITLE).to_owned()
        } else {
            sender.clone()
        };
        let date = loaded
            .and_then(|l| l.mail.date)
            .or_else(|| mail.summary.as_ref().and_then(|s| s.internal_date))
            .map(|d| dates::full_date(d, &now))
            .unwrap_or_default();
        let mut who = row![
            avatar(ui, &sender),
            ui.text(name.clone(), scale.list_unread, p.text)
                .wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);
        if own {
            who = who.push(super::main_window::sent_tag(ui));
        }
        let open = c.open.contains(id);
        let toggle = Message::Thread(ThreadMsg::ToggleMail(*id));
        let card: Element<'a, Message> = if open {
            let address = loaded
                .and_then(|l| l.mail.from.first())
                .and_then(|m| m.email.clone());
            let mut head_line = row![who].spacing(ui.gap(1)).align_y(Alignment::Center);
            if let Some(address) = address {
                head_line =
                    head_line.push(ui.text(format!("<{address}>"), scale.list, p.text_tertiary));
            }
            let mut meta = Vec::new();
            if let Some(l) = loaded
                && !l.mail.to.is_empty()
            {
                meta.push(to_line(&l.mail.to));
            }
            meta.push(date);
            let seal =
                loaded.and_then(|l| super::crypto_view::chips(ui, l, Message::OpenWindow(*id)));
            let head = row![
                mouse_area(
                    column![
                        super::main_window::clipped(head_line),
                        row![
                            Space::new().width(32.0 + ui.gap(2)),
                            ui.text(meta.join(" · "), scale.meta, p.text_secondary)
                        ],
                    ]
                    .spacing(ui.gap(0))
                    .width(Length::Fill)
                )
                .on_press(toggle)
                .interaction(iced::mouse::Interaction::Pointer),
            ]
            .push(seal.unwrap_or_else(|| Space::new().into()))
            .push(
                ui.tip(
                    button(ui.icon(Icon::ExternalLink, t.size.icon_regular, p.text_secondary))
                        .padding(ui.gap(1))
                        .on_press(Message::OpenWindow(*id))
                        .style(style::flat_button(p, t.radius.small)),
                    tr(OPEN_IN_WINDOW),
                ),
            )
            .spacing(ui.gap(2))
            .align_y(Alignment::Start);
            let body: Element<'a, Message> = match &mail.state {
                MailState::Ready(l) if l.hides_content() => ui
                    .text(
                        tr("Verschlüsselte Mail – zum Entsperren in einem eigenen Fenster öffnen."),
                        scale.meta,
                        p.text_tertiary,
                    )
                    .into(),
                MailState::Ready(l) => {
                    let text = text_blocks(ui, &l.body, false, &[], |target| {
                        Message::Thread(ThreadMsg::Hover(target))
                    });
                    copyable(ui, text, place(*id, Part::Body), menu)
                }
                MailState::Loading => ui.text(tr(LOADING), scale.meta, p.text_tertiary).into(),
                MailState::Fetching => ui.text(tr(FETCHING), scale.meta, p.text_tertiary).into(),
                MailState::Missing => ui.text(tr(MISSING), scale.meta, p.warning_text).into(),
                MailState::Failed(e) => ui.text(unreadable(e), scale.meta, p.warning_text).into(),
            };
            container(column![head, body].spacing(ui.gap(3)))
                .padding([ui.gap(3), ui.gap(4)])
                .width(Length::Fill)
                .style(style::card(p.background, p.border, t.radius.large))
                .into()
        } else {
            let snippet = loaded.map(|l| snippet(l)).unwrap_or_default();
            mouse_area(
                container(
                    row![
                        who,
                        super::main_window::clipped(
                            ui.text(snippet, scale.list, p.text_secondary)
                                .wrapping(iced::widget::text::Wrapping::None)
                        ),
                        ui.text(date, scale.meta, p.text_tertiary),
                    ]
                    .spacing(ui.gap(3))
                    .align_y(Alignment::Center),
                )
                .padding([ui.gap(2), ui.gap(4)])
                .width(Length::Fill)
                .clip(true)
                .style(style::card(p.background, p.border, t.radius.large)),
            )
            .on_press(toggle)
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
        };
        cards = cards.push(card);
    }

    let mut outer = column![
        ui.grip(
            scrollable(container(cards).padding([ui.gap(4), ui.gap(5)]))
                .id(CONVERSATION_SCROLL)
                .height(Length::Fill)
        )
    ];
    if let Some(status) = c.hover.as_deref() {
        outer = outer.push(ui.hline());
        outer = outer.push(
            container(ui.text(status, scale.meta, p.text_secondary))
                .padding([ui.gap(1), ui.gap(3)])
                .width(Length::Fill)
                .style(style::surface(p.sidebar, p.text)),
        );
    }
    outer.height(Length::Fill).into()
}
