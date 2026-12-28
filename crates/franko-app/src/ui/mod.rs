//! Ansichten der Fenster.

pub mod about_window;
pub mod account_window;
pub mod compose_highlight;
pub mod compose_window;
pub mod contacts_page;
pub mod controls;
pub mod crypto_view;
pub mod dictionary_page;
pub mod focus;
pub mod html_view;
pub mod identities;
pub mod keys_page;
pub mod mail_text;
pub mod mail_view;
pub mod main_window;
pub mod markdown;
pub mod menu_button;
pub mod passwords_window;
pub mod resizable;
pub mod rich_editor;
pub mod roles_page;
pub mod scroll_grip;
pub mod settings_window;
pub mod signatures_page;
pub mod style;
pub mod system_pages;
pub mod toolbar_page;
pub mod virtual_list;
pub mod window_bar;

use iced::widget::{Container, Svg, container, svg, text, tooltip};
use iced::{Color, Element, Length};

use crate::app::Message;
use crate::icons::Icon;
use crate::theme::{Palette, Tokens};

/// Wartezeit, bis ein Tooltip erscheint (alle Tooltips gehen über [`Ui::tip`]).
pub const TOOLTIP_DELAY: std::time::Duration = std::time::Duration::from_millis(600);

/// Was eine Ansicht zum Zeichnen braucht.
#[derive(Clone, Copy)]
pub struct Ui<'a> {
    pub p: Palette,
    pub t: &'a Tokens,
}

impl Ui<'_> {
    /// Für Inhalte auf der Auswahlfläche (ausgewählte Listenzeilen): Tertiärtext wird zu
    /// Sekundärtext, damit er auch dort 4,5 : 1 Kontrast hält.
    pub fn on_selection(self) -> Self {
        Self {
            p: crate::theme::Palette {
                text_tertiary: self.p.text_secondary,
                ..self.p
            },
            ..self
        }
    }

    /// Abstand aus dem 4-px-Raster (`space.gap`), `index` 0 = 4 px … 5 = 32 px.
    pub fn gap(&self, index: usize) -> f32 {
        self.t
            .space
            .gap
            .get(index)
            .copied()
            .unwrap_or(self.t.space.grid * (index as f32 + 1.0))
    }

    /// Ein Icon in Token-Größe und Farbe.
    pub fn icon<'b>(&self, icon: Icon, size: f32, color: Color) -> Svg<'b> {
        svg(icon.handle())
            .width(size)
            .height(size)
            .style(style::icon_color(color))
    }

    /// Text in einer Stufe der Schriftskala.
    pub fn text<'b>(
        &self,
        content: impl text::IntoFragment<'b>,
        scale: crate::theme::TextStyle,
        color: Color,
    ) -> text::Text<'b> {
        text(content)
            .size(scale.size)
            .font(style::font_for_weight(scale.weight))
            .color(color)
    }

    /// Text mit hervorgehobenen Suchtreffern (M09); ohne `needles` wie [`Ui::text`].
    pub fn marked<'b, M: 'b>(
        &self,
        content: &str,
        needles: &[String],
        scale: crate::theme::TextStyle,
        color: Color,
    ) -> text::Rich<'b, (), M> {
        let ranges = franko_store::search::highlight(content, needles);
        let mut spans: Vec<text::Span<'b, ()>> = Vec::with_capacity(2 * ranges.len() + 1);
        let mut at = 0;
        for r in ranges {
            if r.start > at {
                spans.push(text::Span::new(content[at..r.start].to_owned()));
            }
            spans.push(
                text::Span::new(content[r.clone()].to_owned())
                    .background(self.p.warning_background),
            );
            at = r.end;
        }
        if at < content.len() || spans.is_empty() {
            spans.push(text::Span::new(content[at..].to_owned()));
        }
        iced::widget::rich_text(spans)
            .size(scale.size)
            .font(style::font_for_weight(scale.weight))
            .color(color)
    }

    /// Senkrechte Trennlinie (1 px).
    pub fn vline<'b, M: 'b>(&self) -> Container<'b, M> {
        container(iced::widget::space())
            .width(1)
            .height(Length::Fill)
            .style(style::fill(self.p.border))
    }

    /// Senkrechte Bildlaufleiste mit Griff von mindestens 24 px ([`scroll_grip`]).
    pub fn grip<'b, M: 'b>(&self, content: iced::widget::Scrollable<'b, M>) -> Element<'b, M> {
        scroll_grip::grip(content, self.grip_colors())
    }

    /// Farben eines Griffs (senkrecht wie waagerecht gleich).
    pub fn grip_colors(&self) -> scroll_grip::Colors {
        scroll_grip::Colors {
            grip: self.p.border,
            active: self.p.text_tertiary,
        }
    }

    /// Waagerechte Trennlinie (1 px).
    pub fn hline<'b, M: 'b>(&self) -> Container<'b, M> {
        container(iced::widget::space())
            .width(Length::Fill)
            .height(1)
            .style(style::fill(self.p.border))
    }

    /// Waagerechte Trennlinie in der leisen Randfarbe (innerhalb von Tabellen).
    pub fn hline_soft<'b, M: 'b>(&self) -> Container<'b, M> {
        container(iced::widget::space())
            .width(Length::Fill)
            .height(1)
            .style(style::fill(self.p.border_soft))
    }

    /// Hängt einen Tooltip an (Pflicht für Icon-Knöpfe ohne Text, siehe DESIGN.md). Er erscheint
    /// erst nach [`TOOLTIP_DELAY`], damit er beim Überfahren nicht aufblitzt.
    pub fn tip<'b, M: 'b>(
        &self,
        content: impl Into<Element<'b, M>>,
        label: impl iced::widget::text::IntoFragment<'b>,
    ) -> Element<'b, M> {
        tooltip(
            content,
            container(text(label).size(self.t.typography.scale.meta.size))
                .padding([4, 8])
                .style(style::surface(self.p.toast_background, self.p.toast_text)),
            tooltip::Position::Bottom,
        )
        .delay(TOOLTIP_DELAY)
        .into()
    }
}

/// Beschriftung des Knopfs, der die Seite für App-Passwörter öffnet (auch für Tests).
pub const APP_PASSWORD_BUTTON: &str = "App-Passwort bei Google erstellen";

/// Hinweis „Google verlangt ein App-Passwort“ mit dem Weg dorthin. `page` öffnet der Browser.
pub fn app_password_hint<'a>(ui: Ui<'a>, page: &'static str) -> iced::Element<'a, Message> {
    use iced::widget::{column, container};
    let p = ui.p;
    let t = ui.t;
    container(
        column![
            ui.text(
                franko_core::i18n::tr(
                    "Google nimmt in Mailprogrammen nicht dein normales Passwort an, sondern ein \
                     App-Passwort. Erstelle es in deinem Google-Konto und trage es hier als \
                     Passwort ein. Voraussetzung ist die Bestätigung in zwei Schritten.",
                ),
                t.typography.scale.meta,
                p.text,
            ),
            app_password_button(ui, page),
        ]
        .spacing(ui.gap(2)),
    )
    .padding(ui.gap(3))
    .width(iced::Length::Fill)
    .style(style::card(p.selection, p.border, t.radius.medium))
    .into()
}

/// Öffnet die Seite für App-Passwörter im Browser.
pub fn app_password_button<'a>(ui: Ui<'a>, page: &'static str) -> iced::Element<'a, Message> {
    let p = ui.p;
    iced::widget::button(ui.text(
        franko_core::i18n::tr(APP_PASSWORD_BUTTON),
        ui.t.typography.scale.list,
        p.text,
    ))
    .padding([ui.gap(1), ui.gap(2)])
    .on_press(Message::OpenLink(page.to_owned()))
    .style(style::secondary_button(p, ui.t.radius.medium))
    .into()
}
