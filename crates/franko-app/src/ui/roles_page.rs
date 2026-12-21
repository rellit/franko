//! Einstellungsseite „Sonderordner“ eines Kontos (M07, Mockup `franko-sonderordner.png`): je
//! Rolle die infrage kommenden Ordner mit Haken (gehört dazu), Herkunft und Standardziel; dazu
//! „Weiteren Ordner zuordnen“, Optionen fürs Ordnerbaum und Server und ob das Konto zur
//! gemeinsamen Ansicht gehört (deren Ordner stehen unter „Allgemein“, F5).

use std::fmt;

use franko_core::i18n::tr;
use franko_core::roles::{Origin, SpecialRole};
use franko_core::settings::Settings;
use franko_store::Folder;
use iced::widget::{Space, button, column, container, pick_list, row};
use iced::{Alignment, Element, Length};

use super::main_window::role_title;
use super::{Ui, style};
use crate::app::{AssignForm, Message, RoleMsg};
use crate::folders::{AccountRoles, Role};
use crate::icons::Icon;

/// Beschriftungen (auch für Tests).
pub const TITLE: &str = "Sonderordner";
pub const TARGET: &str = "Ziel";
pub const SERVER_SUFFIX: &str = "vom Server";
pub const SUGGESTION: &str = "Namensvorschlag";
pub const ADDED: &str = "Von dir zugeordnet";
pub const NONE_FOUND: &str = "Kein passender Ordner";
pub const CHOOSE: &str = "Bitte Ordner anhaken und ein Ziel wählen.";
pub const ASSIGN: &str = "Zuordnen";
pub const HIDE_ASSIGNED: &str = "Zugeordnete Ordner im Ordnerbaum nicht noch einmal zeigen";
pub const MARK_ON_SERVER: &str = "Standardziele auch am Server markieren";
pub const MARK_SUPPORTED: &str = "Dein Server unterstützt das (METADATA). Das ändert auch das Verhalten deiner anderen Mailprogramme, die dieses Postfach nutzen.";
pub const MARK_UNSUPPORTED: &str = "Dein Server unterstützt das nicht.";
pub const MARK_UNKNOWN: &str = "Verfügbar, sobald Franko mit dem Server verbunden ist.";
pub const SHARED: &str = "GEMEINSAME ANSICHT";
pub const IN_SHARED: &str = "Mails dieses Kontos auch unter „Gemeinsam“ zeigen";
pub const CHOSEN_IN: &str = "Die Ordner dort sind für alle Konten dieselben.";
pub const GENERAL_LINK: &str = "Ordner unter Allgemein wählen";
pub const SHARED_OFF: &str = "Die gemeinsame Ansicht ist ausgeschaltet.";
pub const TURN_ON: &str = "Unter Allgemein einschalten";

/// Was die Seite außer den Einstellungen braucht.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    pub roles: Option<&'a AccountRoles>,
    pub folders: Option<&'a [Folder]>,
    /// Kann der Server Sonderordner setzen? `None`: noch nicht verbunden.
    pub mark_supported: Option<bool>,
    pub assign: Option<&'a AssignForm>,
    /// Für die Seite „Aktionsleiste“.
    pub toolbar: Option<super::toolbar_page::Context<'a>>,
    /// Für die Seite „Kontakte“.
    pub contacts: Option<&'a crate::app::contacts::Contacts>,
    /// Für die Seite „Signaturen“.
    pub signatures: Option<&'a crate::app::signatures::SignatureEditor>,
    /// Für die Seite „Schlüssel & Zertifikate“ (M12).
    pub keys: Option<super::keys_page::Context<'a>>,
    /// Sprachen der Rechtschreibprüfung (Kontoseite); leer = keine Wörterbücher.
    pub spell_languages: &'a [String],
    /// Benutzerwörterbuch (Seite „Schreiben“).
    pub spell: Option<&'a crate::app::spell::Spell>,
    /// Seiten „Allgemein“, „Tastenkürzel“, „Erweitert“ (M14).
    pub system: super::system_pages::Context<'a>,
    /// Zuletzt entfernte Identität (Rückgängig auf der Kontoseite).
    pub identity_removed: Option<&'a (
        franko_core::account::AccountId,
        usize,
        franko_core::account::Identity,
    )>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RoleChoice(SpecialRole);

impl fmt::Display for RoleChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(role_title(Role::from(self.0)))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FolderChoice {
    name: String,
    label: String,
}

impl fmt::Display for FolderChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label)
    }
}

/// Ordnername mit Pfad, dekodiert („Archiv/2025“).
fn folder_label(f: &Folder) -> String {
    if franko_core::mailbox::is_inbox(&f.info.name) {
        return tr("Posteingang").to_owned();
    }
    franko_core::mailbox::decode_mutf7(&f.info.name)
}

pub fn view<'a>(
    ui: Ui<'a>,
    settings: &'a Settings,
    index: usize,
    ctx: Context<'a>,
) -> iced::widget::Column<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let Some(account) = settings.accounts.get(index) else {
        return column![ui.text(tr(TITLE), scale.preview_subject, p.text)];
    };
    let folders = ctx.folders.unwrap_or_default();
    let label_of = |name: &str| {
        folders
            .iter()
            .find(|f| f.info.name == name)
            .map_or_else(|| name.to_owned(), folder_label)
    };

    // Gesperrt und angehakt: grau statt in Akzentfarbe, sonst wirkt es bedienbar.
    let checkbox = move |on: bool, enabled: bool| {
        let mark: Element<'a, Message> = if on {
            ui.icon(
                Icon::Check,
                12.0,
                if enabled {
                    p.on_accent
                } else {
                    p.text_tertiary
                },
            )
            .into()
        } else {
            Space::new().into()
        };
        let (fill, border) = match (on, enabled) {
            (true, true) => (p.accent, p.accent),
            (true, false) => (p.border_soft, p.border),
            (false, true) => (p.background, p.border),
            (false, false) => (p.background, p.border_soft),
        };
        container(mark)
            .center(18)
            .style(style::card(fill, border, 4.0))
    };
    let radio = move |on: bool, enabled: bool| {
        container(if on {
            container(Space::new())
                .width(8)
                .height(8)
                .style(style::card(p.accent, p.accent, 4.0))
        } else {
            container(Space::new())
        })
        .center(18)
        .style(style::card(
            p.background,
            if on {
                p.accent
            } else if enabled {
                p.border
            } else {
                p.border_soft
            },
            9.0,
        ))
    };
    let check = move |label: &'a str, on: bool, message: Option<Message>| {
        let enabled = message.is_some();
        button(
            row![
                checkbox(on, enabled),
                ui.text(
                    label,
                    scale.mail_body,
                    if enabled { p.text } else { p.text_tertiary }
                )
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press_maybe(message)
        .style(style::flat_button(p, t.radius.small))
    };

    // Spaltenbreiten wie im Mockup.
    let role_w = Length::FillPortion(3);
    let folder_w = Length::FillPortion(5);
    let origin_w = Length::FillPortion(4);
    let target_w = Length::FillPortion(2);
    let cell_pad = [ui.gap(2), ui.gap(3)];
    let head = |text: &'a str, width: Length| {
        container(ui.text(text, scale.label, p.text_tertiary))
            .width(width)
            .padding(cell_pad)
    };
    let mut table = column![
        container(row![
            head(tr("ROLLE"), role_w),
            head(tr("QUELLORDNER"), folder_w),
            head(tr("HERKUNFT"), origin_w),
            head(tr("ZIEL"), target_w),
        ])
        .style(style::fill(p.sidebar)),
    ];

    for role in SpecialRole::ALL {
        table = table.push(ui.hline());
        let entry = ctx.roles.and_then(|r| r.entry(role));
        let candidates = entry
            .map(|e| e.resolved.candidates.as_slice())
            .unwrap_or_default();
        let target = entry.and_then(|e| e.resolved.target.clone());
        let role_cell = |first: bool| -> Element<'a, Message> {
            if first {
                container(
                    row![
                        ui.icon(
                            super::main_window::role_icon(role.into()),
                            t.size.icon_regular,
                            p.text_secondary
                        ),
                        ui.text(role_title(role.into()), scale.list_unread, p.text),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                )
                .width(role_w)
                .padding(cell_pad)
                .into()
            } else {
                Space::new().width(role_w).into()
            }
        };
        if candidates.is_empty() {
            table = table.push(row![
                role_cell(true),
                container(ui.text(tr(NONE_FOUND), scale.list, p.text_tertiary))
                    .width(Length::FillPortion(11))
                    .padding(cell_pad),
            ]);
            continue;
        }
        let mut rows = column![];
        for (n, c) in candidates.iter().enumerate() {
            let label = label_of(&c.name);
            let toggle = Message::Roles(RoleMsg::Source(index, role, c.name.clone(), !c.source));
            let folder_cell = button(
                row![
                    checkbox(c.source, true),
                    ui.text(label, scale.mail_body, p.text)
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .padding([ui.gap(0), ui.gap(1)])
            .on_press(toggle)
            .style(style::flat_button(p, t.radius.small));
            let (chip_text, server) = match c.origin {
                Origin::Server => (format!("{} {}", role.attribute(), tr(SERVER_SUFFIX)), true),
                Origin::Suggestion => (tr(SUGGESTION).to_owned(), false),
                Origin::Added => (tr(ADDED).to_owned(), false),
            };
            let chip = container(ui.text(
                chip_text,
                scale.meta,
                if server { p.success } else { p.text_secondary },
            ))
            .padding([2.0, ui.gap(2)])
            .style(if server {
                style::card(p.success_background, p.success_background, 999.0)
            } else {
                style::card(p.background, p.border, 999.0)
            });
            let is_target = target.as_deref() == Some(c.name.as_str());
            let target_label: Element<'a, Message> = if is_target {
                ui.text(tr(TARGET), scale.mail_body, p.text).into()
            } else {
                Space::new().into()
            };
            let target_cell = button(
                row![radio(is_target, c.source), target_label]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
            )
            .padding([ui.gap(0), ui.gap(1)])
            .on_press_maybe(
                (c.source && !is_target)
                    .then(|| Message::Roles(RoleMsg::Target(index, role, c.name.clone()))),
            )
            .style(style::flat_button(p, t.radius.small));
            if n > 0 {
                rows = rows.push(ui.hline_soft());
            }
            rows = rows.push(
                row![
                    role_cell(n == 0),
                    container(folder_cell)
                        .width(folder_w)
                        .padding([ui.gap(1), ui.gap(2)]),
                    container(chip).width(origin_w).padding(cell_pad),
                    container(target_cell)
                        .width(target_w)
                        .padding([ui.gap(1), ui.gap(2)]),
                ]
                .align_y(Alignment::Center),
            );
        }
        if entry.is_some_and(|e| e.resolved.needs_choice()) {
            rows = rows.push(row![
                Space::new().width(role_w),
                container(ui.text(tr(CHOOSE), scale.meta, p.warning_text))
                    .width(Length::FillPortion(11))
                    .padding(iced::Padding {
                        top: 0.0,
                        right: ui.gap(3),
                        bottom: ui.gap(2),
                        left: ui.gap(3),
                    }),
            ]);
        }
        table = table.push(rows);
    }

    // Weiteren Ordner einer Rolle zuordnen.
    let assign = ctx.assign.cloned().unwrap_or_default();
    let roles: Vec<RoleChoice> = SpecialRole::ALL.into_iter().map(RoleChoice).collect();
    let choices: Vec<FolderChoice> = folders
        .iter()
        .filter(|f| f.info.selectable && !franko_core::mailbox::is_inbox(&f.info.name))
        .map(|f| FolderChoice {
            name: f.info.name.clone(),
            label: folder_label(f),
        })
        .collect();
    let picked_folder = assign
        .folder
        .as_ref()
        .and_then(|n| choices.iter().find(|c| &c.name == n).cloned());
    let can_assign = assign.role.is_some() && picked_folder.is_some();
    let add_row = row![
        ui.icon(Icon::Plus, t.size.icon_regular, p.accent_text),
        ui.text(
            tr("Weiteren Ordner einer Rolle zuordnen:"),
            scale.list,
            p.accent_text
        ),
        pick_list(roles, assign.role.map(RoleChoice), |r: RoleChoice| {
            Message::Roles(RoleMsg::PickRole(r.0))
        })
        .placeholder(tr("Rolle"))
        .text_size(scale.meta.size)
        .padding([2.0, ui.gap(2)])
        .style(style::select(p, t.radius.small))
        .menu_style(style::menu(p, t.radius.small)),
        pick_list(choices, picked_folder, |f: FolderChoice| {
            Message::Roles(RoleMsg::PickFolder(f.name))
        })
        .placeholder(tr("Ordner"))
        .text_size(scale.meta.size)
        .padding([2.0, ui.gap(2)])
        .style(style::select(p, t.radius.small))
        .menu_style(style::menu(p, t.radius.small)),
        button(ui.text(tr(ASSIGN), scale.meta, p.on_accent))
            .padding([2.0, ui.gap(3)])
            .on_press_maybe(can_assign.then_some(Message::Roles(RoleMsg::Assign(index))))
            .style(style::primary_button(p, t.radius.small)),
    ]
    .spacing(ui.gap(2))
    .align_y(Alignment::Center);
    table = table.push(ui.hline());
    table = table.push(container(add_row).padding([ui.gap(3), ui.gap(3)]));

    let card = container(table)
        .width(Length::Fill)
        .style(style::card(p.background, p.border, t.radius.large))
        .clip(true);

    let folder_settings = &account.folders;
    let (mark_note, mark_enabled) = match ctx.mark_supported {
        Some(true) => (tr(MARK_SUPPORTED), true),
        Some(false) => (tr(MARK_UNSUPPORTED), false),
        None => (tr(MARK_UNKNOWN), false),
    };
    let options = column![
        check(
            tr(HIDE_ASSIGNED),
            folder_settings.hide_assigned,
            Some(Message::Roles(RoleMsg::HideAssigned(
                index,
                !folder_settings.hide_assigned
            ))),
        ),
        column![
            check(
                tr(MARK_ON_SERVER),
                folder_settings.mark_on_server,
                (mark_enabled || folder_settings.mark_on_server).then_some(Message::Roles(
                    RoleMsg::MarkOnServer(index, !folder_settings.mark_on_server)
                )),
            ),
            container(ui.text(mark_note, scale.meta, p.text_secondary))
                .padding([0.0, ui.gap(1) + 18.0 + ui.gap(2)]),
        ]
        .spacing(ui.gap(0)),
    ]
    .spacing(ui.gap(2));

    // Gemeinsame Ansicht: nur, ob das Konto dazugehört. Ist sie aus, führt der Link zu
    // „Allgemein“, wo sie eingeschaltet wird.
    let active = settings.shared.active();
    let (note, link) = if active {
        (tr(CHOSEN_IN), tr(GENERAL_LINK))
    } else {
        (tr(SHARED_OFF), tr(TURN_ON))
    };
    let shared = column![
        ui.text(tr(SHARED), scale.label, p.text_tertiary),
        column![
            check(
                tr(IN_SHARED),
                account.in_shared,
                active.then_some(Message::Roles(RoleMsg::InShared(index, !account.in_shared))),
            ),
            container(
                row![
                    ui.text(note, scale.meta, p.text_secondary),
                    button(ui.text(link, scale.meta, p.accent_text))
                        .padding([0.0, ui.gap(1)])
                        .on_press(Message::SettingsPage(super::settings_window::Page::General))
                        .style(style::flat_button(p, t.radius.small)),
                ]
                .spacing(ui.gap(1))
                .align_y(Alignment::Center),
            )
            .padding([0.0, ui.gap(1) + 18.0 + ui.gap(2)]),
        ]
        .spacing(ui.gap(0)),
    ]
    .spacing(ui.gap(2));

    column![
        ui.text(
            format!("{} · {}", tr(TITLE), account.display_name),
            scale.preview_subject,
            p.text
        ),
        ui.text(
            tr(
                "Jede Rolle zeigt die Mails aller angehakten Ordner. Was in die Rolle verschoben wird – \
                 per Knopf, Tastatur oder Drag & Drop –, landet im Standardziel. Änderungen gelten sofort."
            ),
            scale.mail_body,
            p.text_secondary,
        ),
        card,
        options,
        shared,
    ]
}
