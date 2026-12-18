//! Fenster „Über Franko“ nach `docs/design/screens/franko-about.png`: Kopf mit Version, Commit,
//! Build, Plattform, Grafik und Lizenz, Links, „Diagnose kopieren“; Reiter „Info“ (MIT-Lizenz)
//! und „Lizenzen“ (durchsuchbare Liste der Komponenten mit Zusammenfassung je Lizenz und vollem
//! Lizenztext).

use franko_core::i18n::{tr, trf};
use iced::widget::{Column, button, column, container, row, scrollable, text_input};
use iced::{Alignment, Element, Font, Length};

use super::{Ui, style};
use crate::about::{self, Licenses};
use crate::app::{AboutMsg, AboutState, AboutTab, Message};
use crate::help;
use crate::icons::Icon;

/// Beschriftungen (auch für Tests).
pub const COPY: &str = "Diagnose kopieren";
pub const COPIED: &str = "Kopiert";
pub const TAB_INFO: &str = "Info";
pub const TAB_LICENSES: &str = "Lizenzen";
pub const SEARCH: &str = "Komponenten durchsuchen";
/// Zeilen oben im Reiter „Info“.
pub const FACT_VERSION: &str = "Version";
pub const FACT_BUILD: &str = "Build";
pub const FACT_COMMIT: &str = "Commit";
pub const ALL: &str = "Alle";

const LICENSE: &str = include_str!("../../../../LICENSE");

fn msg(m: AboutMsg) -> Message {
    Message::About(m)
}

pub fn view<'a>(ui: Ui<'a>, state: &'a AboutState) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;

    let logo = container(ui.icon(Icon::Mail, 36.0, p.on_accent))
        .center(72)
        .style(style::card(p.accent, p.accent, 18.0));
    let mut version = trf("Version {version}", &[("version", &about::VERSION)]);
    if let Some(tag) = about::BUILD_TAG {
        version.push_str(&format!(" ({tag})"));
    }
    let line1 = format!(
        "{version} · Commit {} · Build {}",
        about::COMMIT,
        about::BUILD_DATE
    );
    let graphics = state
        .graphics
        .clone()
        .unwrap_or_else(|| tr("Grafik wird ermittelt …").to_owned());
    let line2 = format!(
        "{} · {graphics} · {}",
        about::platform(),
        trf("Lizenz: {license}", &[("license", &"MIT")])
    );
    let link = move |icon: Icon, label: &'static str, url: &'static str| {
        button(
            row![
                ui.icon(icon, t.size.icon_small, p.accent_text),
                ui.text(tr(label), scale.list_unread, p.accent_text),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press(Message::OpenLink(url.to_owned()))
        .style(style::flat_button(p, t.radius.small))
    };
    let links = row![
        link(Icon::Globe, "Website", help::SITE),
        link(Icon::FolderOpen, "Quellcode", help::SOURCE),
        link(Icon::Bug, "Fehler melden", help::ISSUES),
    ]
    .spacing(ui.gap(2));
    let copy = button(
        row![
            ui.icon(
                if state.copied {
                    Icon::Check
                } else {
                    Icon::Copy
                },
                t.size.icon_regular,
                p.text_secondary
            ),
            ui.text(
                tr(if state.copied { COPIED } else { COPY }),
                scale.list,
                p.text
            ),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(2), ui.gap(3)])
    .on_press(msg(AboutMsg::Copy))
    .style(style::secondary_button(p, t.radius.medium));
    let header = row![
        logo,
        column![
            ui.text("Franko", scale.preview_subject, p.text).size(28.0),
            ui.text(line1, scale.mail_body, p.text_secondary),
            ui.text(line2, scale.mail_body, p.text_secondary),
            links,
        ]
        .spacing(ui.gap(1))
        .width(Length::Fill),
        copy,
    ]
    .spacing(ui.gap(4))
    .padding([ui.gap(5), ui.gap(5)]);

    let tab = move |label: &'static str, which: AboutTab| {
        let on = state.tab == which;
        button(
            column![
                ui.text(
                    tr(label),
                    if on { scale.list_unread } else { scale.list },
                    if on { p.text } else { p.text_secondary }
                ),
                container(iced::widget::space())
                    .width(Length::Fill)
                    .height(2)
                    .style(style::card(
                        if on { p.accent } else { p.background },
                        if on { p.accent } else { p.background },
                        0.0
                    )),
            ]
            .spacing(ui.gap(1))
            .width(Length::Shrink),
        )
        .padding([0.0, ui.gap(2)])
        .on_press(msg(AboutMsg::Tab(which)))
        .style(style::flat_button(p, 0.0))
    };
    let tabs = row![
        tab(TAB_INFO, AboutTab::Info),
        tab(TAB_LICENSES, AboutTab::Licenses)
    ]
    .spacing(ui.gap(2))
    .padding([0.0, ui.gap(4)]);

    let body: Element<'a, Message> = match state.tab {
        AboutTab::Info => info(ui),
        AboutTab::Licenses => licenses(ui, state),
    };
    column![header, tabs, ui.hline(), body]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Version, Build-Datum und Commit als kleine Tabelle („Version · Build · Commit“).
fn facts<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let mut version = about::VERSION.to_owned();
    if let Some(tag) = about::BUILD_TAG {
        version.push_str(&format!(" ({tag})"));
    }
    let fact = |label: &'static str, value: String| {
        row![
            ui.text(tr(label), scale.mail_body, p.text_secondary)
                .width(FACT_LABEL_WIDTH),
            ui.text(value, scale.mail_body, p.text),
        ]
        .spacing(ui.gap(3))
        .align_y(Alignment::Center)
    };
    column![
        fact(FACT_VERSION, version),
        fact(FACT_BUILD, about::BUILD_DATE.to_owned()),
        fact(FACT_COMMIT, about::COMMIT.to_owned()),
    ]
    .spacing(ui.gap(1))
    .into()
}

/// Breite der Beschriftungen in [`facts`].
const FACT_LABEL_WIDTH: f32 = 96.0;

fn info<'a>(ui: Ui<'a>) -> Element<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let page = column![
        facts(ui),
        ui.text(
            tr("Franko ist ein schlanker, vollständiger IMAP-Mailclient für Windows, Linux und macOS."),
            scale.mail_body,
            p.text
        ),
        ui.text(
            tr("Franko steht unter der MIT-Lizenz und nutzt nur Komponenten mit permissiven Lizenzen."),
            scale.mail_body,
            p.text
        ),
        ui.text(LICENSE, scale.mail_body, p.text)
            .font(Font::MONOSPACE)
            .size(13.0),
    ]
    .spacing(ui.gap(3))
    .padding(ui.gap(5));
    ui.grip(scrollable(page).height(Length::Fill))
}

fn licenses<'a>(ui: Ui<'a>, state: &'a AboutState) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let list = Licenses::embedded();

    let mut chips =
        row![chip(ui, tr(ALL).to_owned(), state.filter.is_none(), None)].spacing(ui.gap(1));
    for (id, count) in list.summary() {
        let on = state.filter.as_deref() == Some(id.as_str());
        chips = chips.push(chip(ui, format!("{id} · {count}"), on, Some(id)));
    }

    let shown = list.filter(&state.query, state.filter.as_deref());
    let mut rows = Column::new();
    for i in &shown {
        let c = &list.components[*i];
        let selected = state.selected == Some(*i);
        rows = rows.push(
            button(
                row![
                    ui.text(c.label(), scale.list, p.text).width(Length::Fill),
                    ui.text(
                        c.license.as_str(),
                        scale.meta,
                        if selected {
                            p.accent_text
                        } else {
                            p.text_secondary
                        }
                    ),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([ui.gap(2), ui.gap(4)])
            .on_press(msg(AboutMsg::Select(*i)))
            .style(style::nav_item(p, selected, 0.0)),
        );
    }
    let left = column![
        container(
            column![
                ui.text(
                    trf(
                        "{count} Komponenten. Franko steht unter der MIT-Lizenz und nutzt nur Komponenten mit permissiven Lizenzen.",
                        &[("count", &list.components.len().to_string())]
                    ),
                    scale.mail_body,
                    p.text_secondary
                ),
                text_input(tr(SEARCH), &state.query)
                    .on_input(|q| msg(AboutMsg::Query(q)))
                    .padding([ui.gap(1) + 2.0, ui.gap(2)])
                    .size(scale.mail_body.size)
                    .style(style::input(p, t.radius.medium)),
                chips.wrap(),
            ]
            .spacing(ui.gap(3))
        )
        .padding(ui.gap(4)),
        ui.grip(scrollable(rows).height(Length::Fill)),
    ]
    .width(Length::Fixed(360.0))
    .height(Length::Fill);

    let detail: Element<'a, Message> = match state.selected.and_then(|i| list.components.get(i)) {
        None => container(ui.text(
            tr("Komponente wählen, um ihre Lizenz zu lesen."),
            scale.mail_body,
            p.text_tertiary,
        ))
        .padding(ui.gap(5))
        .into(),
        Some(c) => {
            let mut meta = format!("{} · {}", c.version, c.license);
            if let Some(repo) = &c.repository {
                meta.push_str(" · ");
                meta.push_str(
                    repo.trim_start_matches("https://")
                        .trim_start_matches("http://"),
                );
            }
            let mut page = column![
                row![
                    ui.text(c.label(), scale.preview_subject, p.text),
                    ui.text(meta, scale.mail_body, p.text_secondary),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            ]
            .spacing(ui.gap(3));
            for text in c.texts.iter().filter_map(|t| list.texts.get(*t)) {
                if c.texts.len() > 1 {
                    page = page.push(ui.text(text.name.as_str(), scale.list_unread, p.text));
                }
                page = page.push(
                    ui.text(about::reflow(&text.text), scale.mail_body, p.text)
                        .font(Font::MONOSPACE)
                        .size(13.0),
                );
            }
            ui.grip(scrollable(page.padding(ui.gap(5))).height(Length::Fill))
        }
    };
    row![left, ui.vline(), container(detail).width(Length::Fill)]
        .height(Length::Fill)
        .into()
}

fn chip<'a>(ui: Ui<'a>, label: String, on: bool, filter: Option<String>) -> Element<'a, Message> {
    button(ui.text(
        label,
        ui.t.typography.scale.meta,
        if on {
            ui.p.accent_text
        } else {
            ui.p.text_secondary
        },
    ))
    .padding([ui.gap(0) + 1.0, ui.gap(2)])
    .on_press(msg(AboutMsg::Filter(filter)))
    .style(style::chip(ui.p, on))
    .into()
}
