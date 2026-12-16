//! Einstellungsseite „Aktionsleiste“ (M08): eigene Verschiebe-Knöpfe anlegen, bearbeiten
//! (Bezeichnung, Icon mit Suche, Ziel Rolle oder Ordner, Verschieben/Kopieren, als gelesen
//! markieren), sortieren (Reihenfolge = Alt+1 … Alt+9) und ausblenden.

use std::collections::BTreeMap;
use std::fmt;

use franko_core::account::{Account, AccountId};
use franko_core::buttons::{ButtonTarget, MoveButton};
use franko_core::i18n::{tr, trf};
use franko_core::mailbox::decode_mutf7;
use franko_core::roles::SpecialRole;
use franko_core::settings::Settings;
use franko_store::Folder;
use iced::widget::{Space, button, column, container, pick_list, row, text_input};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::{ActionMsg, Message};
use crate::folders::{Role, role_title};
use crate::icons::Icon;

/// Beschriftungen (auch für Tests).
pub const TITLE: &str = "Aktionsleiste";
pub const INTRO: &str = "Eigene Verschiebe-Knöpfe stehen in der Leiste nach „Löschen“. Alt+1 bis \
                         Alt+9 lösen die sichtbaren Knöpfe in dieser Reihenfolge aus.";
pub const ADD: &str = "Knopf hinzufügen";
pub const LABEL: &str = "Bezeichnung";
pub const TARGET: &str = "Ziel";
pub const COPY: &str = "Kopieren statt verschieben";
pub const MARK_READ: &str = "Zusätzlich als gelesen markieren";
pub const SHOW_LABEL: &str = "Bezeichnung neben dem Icon zeigen";
pub const ICON_SEARCH: &str = "Icon suchen";
pub const EDIT: &str = "Bearbeiten";
pub const HIDE: &str = "Ausblenden";
pub const SHOW: &str = "Einblenden";
pub const REMOVE: &str = "Entfernen";
pub const EMPTY: &str = "Noch keine eigenen Knöpfe.";

#[derive(Debug, Clone)]
pub enum ToolbarMsg {
    Add,
    Remove(usize),
    Up(usize),
    Down(usize),
    /// Knopf zum Bearbeiten aufklappen.
    Open(Option<usize>),
    Label(usize, String),
    Icon(usize, Icon),
    IconSearch(String),
    Target(usize, TargetChoice),
    Copy(usize, bool),
    MarkRead(usize, bool),
    ShowLabel(usize, bool),
    Hidden(usize, bool),
}

/// Ein wählbares Ziel mit seiner Beschriftung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetChoice(pub ButtonTarget, pub String);

impl fmt::Display for TargetChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.1)
    }
}

/// Was die Seite außer den Einstellungen braucht.
#[derive(Debug, Clone, Copy)]
pub struct Context<'a> {
    pub folders: &'a BTreeMap<AccountId, Vec<Folder>>,
    /// Aufgeklappter Knopf.
    pub open: Option<usize>,
    pub icon_search: &'a str,
}

/// Beschriftung eines Ziels: „Rolle Archiv“ bzw. „Privat · Projekte/Franko“.
pub fn target_label(target: &ButtonTarget, accounts: &[Account]) -> String {
    match target {
        ButtonTarget::Inbox => trf("Rolle {role}", &[("role", &role_title(Role::Inbox))]),
        ButtonTarget::Role { role } => {
            trf("Rolle {role}", &[("role", &role_title((*role).into()))])
        }
        ButtonTarget::Folder { account, folder } => {
            let name = accounts
                .iter()
                .find(|a| a.id == *account)
                .map_or("?", |a| a.display_name.as_str());
            format!("{name} · {}", decode_mutf7(folder))
        }
    }
}

/// Alle wählbaren Ziele: die Rollen, dann die Ordner jedes Kontos.
pub fn targets(
    accounts: &[Account],
    folders: &BTreeMap<AccountId, Vec<Folder>>,
) -> Vec<TargetChoice> {
    let mut out = vec![TargetChoice(
        ButtonTarget::Inbox,
        target_label(&ButtonTarget::Inbox, accounts),
    )];
    for role in [
        SpecialRole::Archive,
        SpecialRole::Junk,
        SpecialRole::Trash,
        SpecialRole::Drafts,
        SpecialRole::Sent,
    ] {
        let t = ButtonTarget::Role { role };
        let label = target_label(&t, accounts);
        out.push(TargetChoice(t, label));
    }
    for a in accounts {
        for f in folders.get(&a.id).into_iter().flatten() {
            if !f.info.selectable {
                continue;
            }
            let t = ButtonTarget::Folder {
                account: a.id.clone(),
                folder: f.info.name.clone(),
            };
            let label = target_label(&t, accounts);
            out.push(TargetChoice(t, label));
        }
    }
    out
}

fn msg(m: ToolbarMsg) -> Message {
    Message::Action(ActionMsg::Toolbar(m))
}

pub fn view<'a>(
    ui: Ui<'a>,
    settings: &'a Settings,
    ctx: Context<'a>,
) -> iced::widget::Column<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let small = |icon: Icon, label: &'a str, message: Option<Message>| -> Element<'a, Message> {
        ui.tip(
            button(ui.icon(icon, t.size.icon_small, p.text_secondary))
                .padding(ui.gap(1))
                .on_press_maybe(message)
                .style(style::flat_button(p, t.radius.small)),
            label,
        )
    };
    let check = move |label: &'a str, on: bool, message: Message| {
        let mark: Element<'a, Message> = if on {
            ui.icon(Icon::Check, 12.0, p.on_accent).into()
        } else {
            Space::new().into()
        };
        let boxed = container(mark).center(16).style(style::card(
            if on { p.accent } else { p.background },
            if on { p.accent } else { p.border },
            4.0,
        ));
        button(
            row![boxed, ui.text(label, scale.mail_body, p.text)]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press(message)
        .style(style::flat_button(p, t.radius.small))
    };

    let buttons = &settings.toolbar.buttons;
    let mut list = column![].spacing(ui.gap(1));
    if buttons.is_empty() {
        list = list.push(ui.text(tr(EMPTY), scale.list, p.text_tertiary));
    }
    // Alt+n zählt nur sichtbare Knöpfe.
    let mut shortcut = 0;
    for (i, b) in buttons.iter().enumerate() {
        let icon = Icon::from_name(&b.icon).unwrap_or(Icon::Folder);
        let key = if b.hidden {
            String::new()
        } else {
            shortcut += 1;
            if shortcut <= 9 {
                format!("Alt+{shortcut}")
            } else {
                String::new()
            }
        };
        let text_color = if b.hidden { p.text_tertiary } else { p.text };
        let open = ctx.open == Some(i);
        let head = row![
            small(
                if b.hidden { Icon::EyeOff } else { Icon::Eye },
                tr(if b.hidden { SHOW } else { HIDE }),
                Some(msg(ToolbarMsg::Hidden(i, !b.hidden))),
            ),
            ui.icon(icon, t.size.icon_regular, text_color),
            ui.text(b.label.clone(), scale.list_unread, text_color)
                .width(Length::FillPortion(3)),
            ui.text(
                target_label(&b.target, &settings.accounts),
                scale.list,
                p.text_secondary
            )
            .width(Length::FillPortion(4)),
            ui.text(key, scale.meta, p.text_tertiary).width(56),
            small(
                Icon::ChevronUp,
                tr("Nach oben"),
                (i > 0).then(|| msg(ToolbarMsg::Up(i)))
            ),
            small(
                Icon::ChevronDown,
                tr("Nach unten"),
                (i + 1 < buttons.len()).then(|| msg(ToolbarMsg::Down(i))),
            ),
            small(
                Icon::Settings,
                tr(EDIT),
                Some(msg(ToolbarMsg::Open(if open { None } else { Some(i) }))),
            ),
            small(Icon::X, tr(REMOVE), Some(msg(ToolbarMsg::Remove(i)))),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center);
        let mut card = column![head].spacing(ui.gap(2));
        if open {
            card = card.push(editor(ui, settings, ctx, i, b, check));
        }
        list = list.push(
            container(card)
                .padding([ui.gap(1), ui.gap(2)])
                .width(Length::Fill)
                .style(style::card(p.background, p.border, t.radius.medium)),
        );
    }

    let add = button(
        row![
            ui.icon(Icon::Plus, t.size.icon_small, p.text),
            ui.text(tr(ADD), scale.list, p.text),
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(1), ui.gap(2)])
    .on_press(msg(ToolbarMsg::Add))
    .style(style::secondary_button(p, t.radius.medium));

    column![
        ui.text(tr(TITLE), scale.preview_subject, p.text),
        ui.text(tr(INTRO), scale.list, p.text_secondary),
        list,
        add,
    ]
    .spacing(ui.gap(3))
}

/// Felder eines aufgeklappten Knopfs.
fn editor<'a>(
    ui: Ui<'a>,
    settings: &'a Settings,
    ctx: Context<'a>,
    i: usize,
    b: &'a MoveButton,
    check: impl Fn(&'a str, bool, Message) -> iced::widget::Button<'a, Message>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let field = |label: &'a str, content: Element<'a, Message>| {
        row![
            ui.text(label, scale.list, p.text_secondary).width(120),
            content
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center)
    };
    let label = text_input(tr(LABEL), &b.label)
        .on_input(move |s| msg(ToolbarMsg::Label(i, s)))
        .padding([ui.gap(1), ui.gap(2)])
        .style(style::input(p, t.radius.small));
    let choices = targets(&settings.accounts, ctx.folders);
    let selected = choices.iter().find(|c| c.0 == b.target).cloned();
    let target = pick_list(choices, selected, move |c: TargetChoice| {
        msg(ToolbarMsg::Target(i, c))
    })
    .text_size(scale.list.size)
    .padding([ui.gap(1), ui.gap(2)])
    .style(style::select(p, t.radius.small));

    let search = text_input(tr(ICON_SEARCH), ctx.icon_search)
        .on_input(|s| msg(ToolbarMsg::IconSearch(s)))
        .padding([ui.gap(1), ui.gap(2)])
        .width(220)
        .style(style::input(p, t.radius.small));
    let needle = ctx.icon_search.trim().to_lowercase();
    let mut grid = column![].spacing(ui.gap(1));
    let mut line = row![].spacing(ui.gap(1));
    let mut n = 0;
    for icon in Icon::ALL
        .into_iter()
        .filter(|icon| icon.name().contains(&needle))
    {
        let chosen = icon.name() == b.icon;
        line = line.push(
            ui.tip(
                button(ui.icon(
                    icon,
                    t.size.icon_regular,
                    if chosen {
                        p.on_accent
                    } else {
                        p.text_secondary
                    },
                ))
                .padding(ui.gap(1))
                .on_press(msg(ToolbarMsg::Icon(i, icon)))
                .style(move |theme, status| {
                    if chosen {
                        style::primary_button(p, t.radius.small)(theme, status)
                    } else {
                        style::flat_button(p, t.radius.small)(theme, status)
                    }
                }),
                icon.name(),
            ),
        );
        n += 1;
        if n % 12 == 0 {
            grid = grid.push(line);
            line = row![].spacing(ui.gap(1));
        }
    }
    grid = grid.push(line);

    column![
        field(tr(LABEL), label.into()),
        field(tr(TARGET), target.into()),
        field("Icon", column![search, grid].spacing(ui.gap(1)).into()),
        check(tr(COPY), b.copy, msg(ToolbarMsg::Copy(i, !b.copy))),
        check(
            tr(MARK_READ),
            b.mark_read,
            msg(ToolbarMsg::MarkRead(i, !b.mark_read))
        ),
        check(
            tr(SHOW_LABEL),
            b.show_label,
            msg(ToolbarMsg::ShowLabel(i, !b.show_label))
        ),
    ]
    .spacing(ui.gap(2))
    .into()
}
