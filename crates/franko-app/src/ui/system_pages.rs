//! Einstellungsseiten aus M14: „Allgemein“ (mit der gemeinsamen Ansicht, F5), „Tastenkürzel“,
//! „Erweitert“ sowie die Ergänzungen der Konto- und Schreiben-Seite (Benachrichtigungen,
//! Synchronisation, externe Inhalte, Prüfungen).

use std::path::PathBuf;

use franko_core::account::{Account, ImageRule};
use franko_core::i18n::{tr, trf};
use franko_core::keys::{Command, Keymap};
use franko_core::roles::SpecialRole;
use franko_core::settings::{LogLevel, Settings};
use iced::widget::{Column, button, column, container, row};
use iced::{Alignment, Element, Length};

use super::main_window::{MENU_ALL_FOLDERS, MOVE_DOWN, MOVE_UP};
use super::{Ui, style};
use crate::app::{Message, RoleMsg, SystemMsg};
use crate::folders::{Role, role_title};
use crate::icons::Icon;

/// Was die Seiten zusätzlich zu den Einstellungen brauchen.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// Gibt es einen Infobereich? `None`: unbekannt (noch nicht gestartet, Tests).
    pub tray: Option<bool>,
    /// Läuft als Flatpak: keine eigene Update-Prüfung.
    pub flatpak: bool,
    /// Befehl, dessen neues Kürzel gerade aufgenommen wird.
    pub capture: Option<Command>,
    /// Kontoseite: Ordner ohne Abo und alle Ordner, die eines brauchen.
    pub unsubscribed: (usize, usize),
    /// Speicherorte (Beschriftung, Pfad).
    pub locations: &'a [(&'static str, PathBuf)],
    /// Konten, deren Cache gerade geleert wird.
    pub clearing: &'a [franko_core::account::AccountId],
    /// Konto, dessen Entfernen gerade bestätigt werden soll (M13).
    pub removing: Option<&'a franko_core::account::AccountId>,
    /// Konto, dessen Name gerade geändert wird, mit Entwurf (F6).
    pub rename: Option<&'a (franko_core::account::AccountId, String)>,
}

/// Beschriftungen (auch für Tests).
pub const CLOSE_TO_TRAY: &str = "Beim Schließen in den Infobereich minimieren";
pub const CHECK_UPDATES: &str = "Nach Updates suchen";
pub const FLATPAK_UPDATES: &str =
    "Franko läuft als Flatpak. Neue Versionen kommen mit den Updates deiner Flatpak-Apps.";
pub const SHARED_ON: &str = "Konten oben unter „Gemeinsam“ zusammenfassen";
pub const SHARED_HINT: &str =
    "Erscheint ab zwei Konten. Ob ein Konto dazugehört, legst du bei seinen Sonderordnern fest.";
pub const NOTIFY: &str = "Bei neuen Mails im Posteingang benachrichtigen";
pub const CHECK_SUBJECT: &str = "Auf leeren Betreff hinweisen";
pub const CHECK_ATTACHMENT: &str = "Auf vergessenen Anhang hinweisen";
pub const CLEAR_CACHE: &str = "Cache leeren";
pub const EDIT_SERVERS: &str = "Server ändern …";
pub const REMOVE_ACCOUNT: &str = "Konto entfernen";
pub const REMOVE_CONFIRM: &str = "Endgültig entfernen";
pub const CLEAR_ALL: &str = "Cache aller Konten leeren";
pub const OPEN_FOLDER: &str = "Öffnen";
pub const CHANGE: &str = "Ändern";
pub const PRESS_KEYS: &str = "Tasten drücken … (Esc bricht ab)";
pub const NO_SHORTCUT: &str = "Kein Kürzel";
pub const RESET: &str = "Zurücksetzen";
pub const RESET_ALL: &str = "Alle zurücksetzen";
pub const RENAME: &str = "Umbenennen";
pub const RENAME_SAVE: &str = "Übernehmen";
pub const RENAME_CANCEL: &str = "Abbrechen";
pub const ACCOUNT_NAME: &str = "Name des Kontos";
/// Kennungen von Feld und Stift (Fokus, Tests).
pub const RENAME_INPUT: &str = "konto-name";
pub const RENAME_BUTTON: &str = "konto-umbenennen";

/// Optionszeile (runder Punkt), die ganze Zeile klickbar.
pub fn option<'a>(
    ui: Ui<'a>,
    label: impl iced::widget::text::IntoFragment<'a>,
    selected: bool,
    message: Message,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let dot = container(if selected {
        container(iced::widget::space())
            .width(8)
            .height(8)
            .style(style::card(p.accent, p.accent, 4.0))
    } else {
        container(iced::widget::space())
    })
    .center(16)
    .style(style::card(
        p.background,
        if selected { p.accent } else { p.border },
        8.0,
    ));
    button(
        row![dot, ui.text(label, t.typography.scale.mail_body, p.text)]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .on_press(message)
    .style(style::flat_button(p, t.radius.small))
    .into()
}

/// Ankreuzfeld als ganze klickbare Zeile.
pub fn check<'a>(
    ui: Ui<'a>,
    label: impl iced::widget::text::IntoFragment<'a>,
    on: bool,
    message: Message,
) -> Element<'a, Message> {
    check_maybe(ui, label, on, Some(message))
}

/// Ankreuzfeld als ganze klickbare Zeile; ohne `message` ausgegraut.
pub fn check_maybe<'a>(
    ui: Ui<'a>,
    label: impl iced::widget::text::IntoFragment<'a>,
    on: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let enabled = message.is_some();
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
        iced::widget::space().into()
    };
    let (fill, border) = match (on, enabled) {
        (true, true) => (p.accent, p.accent),
        (true, false) => (p.border_soft, p.border),
        (false, true) => (p.background, p.border),
        (false, false) => (p.background, p.border_soft),
    };
    let boxed = container(mark)
        .center(16)
        .style(style::card(fill, border, 4.0));
    button(
        row![
            boxed,
            ui.text(
                label,
                t.typography.scale.mail_body,
                if enabled { p.text } else { p.text_tertiary }
            )
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center),
    )
    .padding([ui.gap(0), ui.gap(1)])
    .on_press_maybe(message)
    .style(style::flat_button(p, t.radius.small))
    .into()
}

/// Knopf mit Rahmen; ohne `message` ausgegraut.
pub fn small_button<'a>(
    ui: Ui<'a>,
    label: impl iced::widget::text::IntoFragment<'a>,
    message: Option<Message>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    button(ui.text(label, t.typography.scale.list, p.text))
        .padding([ui.gap(1), ui.gap(2)])
        .on_press_maybe(message)
        .style(style::secondary_button(p, t.radius.medium))
        .into()
}

fn heading<'a>(ui: Ui<'a>, label: &'static str) -> Element<'a, Message> {
    ui.text(tr(label), ui.t.typography.scale.label, ui.p.text_tertiary)
        .into()
}

fn hint<'a>(ui: Ui<'a>, text: impl iced::widget::text::IntoFragment<'a>) -> Element<'a, Message> {
    ui.text(text, ui.t.typography.scale.meta, ui.p.text_tertiary)
        .into()
}

fn sys(m: SystemMsg) -> Message {
    Message::System(m)
}

/// Seite „Allgemein“.
pub fn general<'a>(ui: Ui<'a>, settings: &'a Settings, ctx: Context<'a>) -> Column<'a, Message> {
    let scale = &ui.t.typography.scale;
    let shared = shared_view(ui, settings);
    let on = settings.general.close_to_tray;
    let mut tray = column![
        heading(ui, "INFOBEREICH"),
        check(
            ui,
            tr(CLOSE_TO_TRAY),
            on,
            sys(SystemMsg::CloseToTray(!on))
        ),
        hint(
            ui,
            tr("Franko läuft dann weiter, meldet neue Mails und zeigt die Zahl der ungelesenen im Symbol.")
        ),
    ]
    .spacing(ui.gap(2));
    if ctx.tray == Some(false) {
        tray = tray.push(ui.text(
            tr("Auf diesem System gibt es keinen Infobereich – Schließen beendet Franko."),
            scale.meta,
            ui.p.warning_text,
        ));
    }
    let updates_on = settings.general.check_updates;
    let updates = if ctx.flatpak {
        column![heading(ui, "UPDATES"), hint(ui, tr(FLATPAK_UPDATES))]
    } else {
        column![
        heading(ui, "UPDATES"),
        check(
            ui,
            tr(CHECK_UPDATES),
            updates_on,
            sys(SystemMsg::CheckUpdates(!updates_on))
        ),
        hint(
            ui,
            tr(
                "Beim Start fragt Franko bei GitHub nach, ob eine neue Version erschienen ist, und \
                zeigt dann einen Hinweis in der Statusleiste. Franko lädt nichts herunter und \
                installiert nichts selbst."
            )
        ),
    ]
    }
    .spacing(ui.gap(2));
    column![
        ui.text(tr("Allgemein"), scale.preview_subject, ui.p.text),
        shared,
        tray,
        updates
    ]
    .spacing(ui.gap(5))
}

/// Abschnitt „Gemeinsame Ansicht“ (F5): Hauptschalter, darunter die Ordner. Ist er aus, bleibt
/// die Auswahl stehen, aber gesperrt. Welche Konten dazugehören, steht bei ihren Sonderordnern.
fn shared_view<'a>(ui: Ui<'a>, settings: &'a Settings) -> Column<'a, Message> {
    let shared = &settings.shared;
    let on = shared.enabled;
    let roles = |m: RoleMsg| Message::Roles(m);
    let mut folders = column![check_maybe(
        ui,
        role_title(Role::Inbox),
        shared.inbox,
        on.then(|| roles(RoleMsg::SharedInbox(!shared.inbox))),
    )]
    .spacing(ui.gap(1));
    for role in SpecialRole::ALL {
        let picked = shared.roles.contains(&role);
        folders = folders.push(check_maybe(
            ui,
            role_title(role.into()),
            picked,
            on.then(|| roles(RoleMsg::Shared(role, !picked))),
        ));
    }
    // Eingerückt, sodass die Kästchen unter der Beschriftung des Hauptschalters stehen.
    let indent = 16.0 + ui.gap(2);
    column![
        heading(ui, super::roles_page::SHARED),
        check(ui, tr(SHARED_ON), on, roles(RoleMsg::SharedOn(!on))),
        container(folders).padding(iced::Padding {
            left: indent,
            ..iced::Padding::ZERO
        }),
        hint(ui, tr(SHARED_HINT)),
    ]
    .spacing(ui.gap(2))
}

/// Überschrift der Kontoseite: der Name mit Stift; nach einem Klick darauf ein Feld mit ✓ und ✕
/// (F6). Leer lässt sich der Name nicht übernehmen.
pub fn account_name<'a>(
    ui: Ui<'a>,
    account: &'a Account,
    (index, count): (usize, usize),
    ctx: Context<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let icon_button = move |icon: Icon, color, message: Option<Message>, tip: &'static str| {
        ui.tip(
            button(ui.icon(icon, t.size.icon_regular, color))
                .padding(ui.gap(1))
                .on_press_maybe(message)
                .style(style::flat_button(p, t.radius.small)),
            tr(tip),
        )
    };
    match ctx.rename {
        Some((id, draft)) if *id == account.id => {
            let save = (!draft.trim().is_empty()).then_some(sys(SystemMsg::RenameSave));
            row![
                iced::widget::text_input(tr(ACCOUNT_NAME), draft)
                    .id(RENAME_INPUT)
                    .on_input(|s| sys(SystemMsg::RenameInput(s)))
                    .on_submit_maybe(save.clone())
                    .padding([ui.gap(1), ui.gap(2)])
                    .size(scale.preview_subject.size)
                    .width(Length::Fixed(360.0))
                    .style(style::input(p, t.radius.medium)),
                icon_button(
                    Icon::Check,
                    if save.is_some() {
                        p.accent_text
                    } else {
                        p.text_tertiary
                    },
                    save,
                    RENAME_SAVE
                ),
                icon_button(
                    Icon::X,
                    p.text_secondary,
                    Some(sys(SystemMsg::RenameCancel)),
                    RENAME_CANCEL
                ),
            ]
            .spacing(ui.gap(1))
            .align_y(Alignment::Center)
            .into()
        }
        _ => row![
            ui.text(account.display_name.as_str(), scale.preview_subject, p.text),
            ui.tip(
                button(
                    container(ui.icon(Icon::SquarePen, t.size.icon_regular, p.text_secondary))
                        .id(RENAME_BUTTON)
                )
                .padding(ui.gap(1))
                .on_press(sys(SystemMsg::RenameStart(account.id.clone())))
                .style(style::flat_button(p, t.radius.small)),
                tr(RENAME),
            ),
            if count > 1 {
                let step = |icon, up: bool, possible: bool, tip| {
                    icon_button(
                        icon,
                        if possible {
                            p.text_secondary
                        } else {
                            p.text_tertiary
                        },
                        possible.then(|| sys(SystemMsg::MoveAccount(account.id.clone(), up))),
                        tip,
                    )
                };
                row![
                    step(Icon::ChevronUp, true, index > 0, MOVE_UP),
                    step(Icon::ChevronDown, false, index + 1 < count, MOVE_DOWN),
                ]
            } else {
                row![]
            },
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center)
        .into(),
    }
}

pub const SUBSCRIBE_ALL: &str = "Alle abonnieren";

/// Hinweis der Kontoseite auf nicht abonnierte Ordner; deutlicher, wenn es alle sind.
pub fn unsubscribed<'a>(
    ui: Ui<'a>,
    account: &'a Account,
    index: usize,
    ctx: Context<'a>,
) -> Option<Element<'a, Message>> {
    let (missing, all) = ctx.unsubscribed;
    if missing == 0 {
        return None;
    }
    let (p, t) = (ui.p, ui.t);
    let scale = &t.typography.scale;
    let none = missing == all;
    let text = if none {
        tr("Auf diesem Server ist keiner deiner eigenen Ordner abonniert. Franko zeigt und aktualisiert von selbst nur abonnierte Ordner.").to_owned()
    } else {
        trf(
            "Nicht abonniert: {n} von {all} Ordnern. Franko zeigt und aktualisiert von selbst nur abonnierte Ordner.",
            &[("n", &missing.to_string()), ("all", &all.to_string())],
        )
    };
    let action = |label: &'static str, message: RoleMsg| {
        button(ui.text(tr(label), scale.list, p.text))
            .padding([ui.gap(1), ui.gap(2)])
            .on_press(Message::Roles(message))
            .style(style::secondary_button(p, t.radius.small))
    };
    let mut actions = row![action(SUBSCRIBE_ALL, RoleMsg::SubscribeAll(index))].spacing(ui.gap(2));
    if !account.folders.show_all {
        actions = actions.push(action(MENU_ALL_FOLDERS, RoleMsg::ShowAll(index)));
    }
    let (icon, color) = if none {
        (Icon::TriangleAlert, p.warning_text)
    } else {
        (Icon::EyeOff, p.text_secondary)
    };
    Some(
        column![
            heading(ui, "ORDNER"),
            row![
                ui.icon(icon, t.size.icon_regular, color),
                ui.text(text, scale.mail_body, color).width(Length::Fill),
            ]
            .spacing(ui.gap(2)),
            actions,
        ]
        .spacing(ui.gap(2))
        .into(),
    )
}

/// Ergänzungen der Kontoseite: Benachrichtigungen, Synchronisation, externe Inhalte.
pub fn account<'a>(ui: Ui<'a>, account: &'a Account, ctx: Context<'a>) -> Column<'a, Message> {
    let id = account.id.clone();
    let server = servers(ui, account, ctx);
    let notify = column![
        heading(ui, "BENACHRICHTIGUNGEN"),
        check(
            ui,
            tr(NOTIFY),
            account.notify,
            sys(SystemMsg::Notify(id.clone(), !account.notify)),
        ),
    ]
    .spacing(ui.gap(2));

    let sync = &account.sync;
    let choices = |label: &'static str,
                   current: u32,
                   values: &[(u32, String)],
                   make: &dyn Fn(u32) -> SystemMsg| {
        let mut r = row![
            ui.text(tr(label), ui.t.typography.scale.mail_body, ui.p.text)
                .width(Length::Fixed(220.0))
        ]
        .spacing(ui.gap(1))
        .align_y(Alignment::Center);
        for (value, text) in values {
            r = r.push(
                button(ui.text(text.clone(), ui.t.typography.scale.list, ui.p.text))
                    .padding([ui.gap(0), ui.gap(2)])
                    .on_press(sys(make(*value)))
                    .style(style::chip(ui.p, *value == current)),
            );
        }
        r
    };
    let days: Vec<(u32, String)> = [7, 30, 90, 365]
        .into_iter()
        .map(|d| (d, trf("{n} Tage", &[("n", &d.to_string())])))
        .collect();
    let minutes: Vec<(u32, String)> = [60, 300, 900, 1800]
        .into_iter()
        .map(|s| (s, trf("{n} Min.", &[("n", &(s / 60).to_string())])))
        .collect();
    let connections: Vec<(u32, String)> = [1, 2, 3, 4]
        .into_iter()
        .map(|n| (n, n.to_string()))
        .collect();
    let a = id.clone();
    let b = id.clone();
    let c = id.clone();
    let sync = column![
        heading(ui, "SYNCHRONISATION"),
        choices(
            "Inhalte vorab laden",
            sync.prefetch_days,
            &days,
            &move |v| SystemMsg::Prefetch(a.clone(), v)
        ),
        choices(
            "Abfrageintervall",
            sync.poll_interval_secs,
            &minutes,
            &move |v| SystemMsg::PollInterval(b.clone(), v)
        ),
        choices(
            "Verbindungen",
            sync.max_connections,
            &connections,
            &move |v| SystemMsg::Connections(c.clone(), v)
        ),
        hint(
            ui,
            tr("Kopfzeilen lädt Franko immer für alle Mails, Mails über 1 MB erst beim Öffnen. Mit einer Verbindung entfällt Push; dann fragt Franko auch den Posteingang im Intervall ab.")
        ),
    ]
    .spacing(ui.gap(2));

    let mut images = column![heading(ui, "EXTERNE INHALTE")].spacing(ui.gap(2));
    for (label, rule) in [
        ("Wie unter „Lesen“ eingestellt", ImageRule::Global),
        ("Nie automatisch", ImageRule::Never),
        ("Vertrauenswürdige Absender", ImageRule::TrustedSenders),
        ("Immer", ImageRule::Always),
    ] {
        images = images.push(option(
            ui,
            tr(label),
            account.images == rule,
            sys(SystemMsg::Images(id.clone(), rule)),
        ));
    }
    column![server, notify, sync, images].spacing(ui.gap(4))
}

/// Abschnitt „Server“ der Kontoseite: Übersicht, „Server ändern …“, „Konto entfernen“ (M13).
fn servers<'a>(ui: Ui<'a>, account: &'a Account, ctx: Context<'a>) -> Column<'a, Message> {
    use franko_core::account::{AuthMethod, Protocol};
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let id = account.id.clone();
    let line = |protocol: Protocol| {
        let s = account.server(protocol);
        let how = match s.auth {
            AuthMethod::OAuth2 => tr("Anmeldung im Browser (OAuth2)").to_owned(),
            AuthMethod::External => tr("Client-Zertifikat").to_owned(),
            _ if s.client_cert.is_some() => tr("Passwort und Client-Zertifikat").to_owned(),
            _ => tr("Passwort").to_owned(),
        };
        let name = match protocol {
            Protocol::Imap => "IMAP",
            Protocol::Smtp => "SMTP",
        };
        row![
            ui.text(name, scale.list_unread, p.text)
                .width(Length::Fixed(60.0)),
            ui.text(format!("{}:{}", s.host, s.port), scale.list, p.text)
                .width(Length::Fill),
            ui.text(how, scale.meta, p.text_secondary),
        ]
        .spacing(ui.gap(2))
        .align_y(Alignment::Center)
    };
    let mut col = column![
        heading(ui, "SERVER"),
        line(Protocol::Imap),
        line(Protocol::Smtp),
    ]
    .spacing(ui.gap(2));
    if ctx.removing == Some(&account.id) {
        col =
            col.push(
                container(
                    column![
                    ui.text(
                        tr("Franko entfernt das Konto mit seinem Cache, dem Postausgang und den \
                            gespeicherten Passwörtern, Tokens und Zertifikat-Passphrasen. Die \
                            Mails auf dem Server bleiben."),
                        scale.meta,
                        p.text
                    ),
                    row![
                        button(ui.text(tr(REMOVE_CONFIRM), scale.list, p.on_accent))
                            .padding([ui.gap(1), ui.gap(2)])
                            .on_press(sys(SystemMsg::RemoveAccount(id.clone(), true)))
                            .style(style::danger_button(p, ui.t.radius.medium)),
                        small_button(ui, tr("Abbrechen"), Some(sys(SystemMsg::CancelRemove))),
                    ]
                    .spacing(ui.gap(2)),
                ]
                    .spacing(ui.gap(2)),
                )
                .padding(ui.gap(3))
                .width(Length::Fill)
                .style(style::card(p.background, p.danger, ui.t.radius.medium)),
            );
    } else {
        col = col.push(
            row![
                small_button(
                    ui,
                    tr(EDIT_SERVERS),
                    Some(sys(SystemMsg::EditServers(id.clone())))
                ),
                small_button(
                    ui,
                    tr(REMOVE_ACCOUNT),
                    Some(sys(SystemMsg::RemoveAccount(id.clone(), false)))
                ),
            ]
            .spacing(ui.gap(2)),
        );
    }
    col
}

/// Ergänzung der Seite „Schreiben“: Prüfungen vor dem Senden.
pub fn writing_checks<'a>(ui: Ui<'a>, settings: &'a Settings) -> Column<'a, Message> {
    let w = &settings.writing;
    column![
        heading(ui, "PRÜFUNGEN VOR DEM SENDEN"),
        check(
            ui,
            tr(CHECK_SUBJECT),
            w.check_subject,
            sys(SystemMsg::CheckSubject(!w.check_subject))
        ),
        check(
            ui,
            tr(CHECK_ATTACHMENT),
            w.check_attachment,
            sys(SystemMsg::CheckAttachment(!w.check_attachment))
        ),
        hint(
            ui,
            tr("Zu große Mails meldet Franko immer, wenn der Server eine Grenze nennt.")
        ),
    ]
    .spacing(ui.gap(2))
}

/// Name eines Befehls in der Oberflächensprache.
pub fn command_label(command: Command) -> String {
    match command.move_button() {
        Some(n) => trf(command.label(), &[("n", &(n + 1).to_string())]),
        None => tr(command.label()).to_owned(),
    }
}

/// Seite „Tastenkürzel“.
pub fn shortcuts<'a>(ui: Ui<'a>, settings: &'a Settings, ctx: Context<'a>) -> Column<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let keymap = Keymap::new(&settings.keys);
    let mut list = column![].spacing(ui.gap(1));
    for command in Command::ALL {
        let shown: Element<'a, Message> = if ctx.capture == Some(command) {
            ui.text(tr(PRESS_KEYS), scale.list_unread, p.accent_text)
                .into()
        } else {
            match keymap.shortcut(command) {
                Some(s) => container(ui.text(s.to_string(), scale.list, p.text))
                    .padding([1.0, ui.gap(1)])
                    .style(style::card(p.field, p.border, ui.t.radius.small))
                    .into(),
                None => ui.text(tr(NO_SHORTCUT), scale.list, p.text_tertiary).into(),
            }
        };
        let shared = Keymap::sharing(&settings.keys, command);
        let mut name = column![ui.text(command_label(command), scale.mail_body, p.text)];
        if !shared.is_empty() {
            let others = shared
                .iter()
                .map(|c| command_label(*c))
                .collect::<Vec<_>>()
                .join(", ");
            name = name.push(ui.text(
                trf("Doppelt belegt mit: {commands}", &[("commands", &others)]),
                scale.meta,
                p.warning_text,
            ));
        }
        let changed = settings.keys.contains_key(&command);
        list = list.push(
            row![
                name.width(Length::Fill),
                container(shown).width(Length::Fixed(200.0)),
                small_button(ui, tr(CHANGE), Some(sys(SystemMsg::Capture(Some(command))))),
                small_button(
                    ui,
                    tr(NO_SHORTCUT),
                    keymap
                        .shortcut(command)
                        .is_some()
                        .then(|| sys(SystemMsg::ClearShortcut(command)))
                ),
                small_button(
                    ui,
                    tr(RESET),
                    changed.then(|| sys(SystemMsg::ResetShortcut(command)))
                ),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }
    column![
        ui.text(tr("Tastenkürzel"), scale.preview_subject, p.text),
        hint(
            ui,
            tr(
                "„Strg“ steht auf dem Mac für Cmd. Bei doppelt belegten Kürzeln gilt das geänderte."
            )
        ),
        list,
        row![small_button(
            ui,
            tr(RESET_ALL),
            (!settings.keys.is_empty()).then(|| sys(SystemMsg::ResetShortcuts))
        )],
    ]
}

/// Seite „Erweitert“.
pub fn advanced<'a>(ui: Ui<'a>, settings: &'a Settings, ctx: Context<'a>) -> Column<'a, Message> {
    let p = ui.p;
    let scale = &ui.t.typography.scale;
    let busy = !ctx.clearing.is_empty();
    let mut cache = column![
        heading(ui, "CACHE"),
        hint(
            ui,
            tr("Löscht die lokale Kopie der Mails. Franko lädt sie vom Server neu; Postausgang, Entwürfe und noch nicht übertragene Änderungen bleiben erhalten.")
        ),
    ]
    .spacing(ui.gap(2));
    for account in &settings.accounts {
        let clearing = ctx.clearing.contains(&account.id);
        cache = cache.push(
            row![
                ui.text(account.display_name.as_str(), scale.mail_body, p.text)
                    .width(Length::Fill),
                if clearing {
                    Element::from(ui.text(tr("Wird geleert …"), scale.meta, p.text_tertiary))
                } else {
                    small_button(
                        ui,
                        tr(CLEAR_CACHE),
                        Some(sys(SystemMsg::ClearCache(Some(account.id.clone())))),
                    )
                },
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }
    if settings.accounts.len() > 1 {
        cache = cache.push(row![small_button(
            ui,
            tr(CLEAR_ALL),
            (!busy).then(|| sys(SystemMsg::ClearCache(None)))
        )]);
    }

    let mut log = column![heading(ui, "PROTOKOLL")].spacing(ui.gap(2));
    for level in LogLevel::ALL {
        log = log.push(option(
            ui,
            tr(level.label()),
            settings.advanced.log_level == level,
            sys(SystemMsg::LogLevel(level)),
        ));
    }
    log = log.push(hint(
        ui,
        tr("Das Protokoll enthält keine Passwörter und keine Mailinhalte, Adressen nur gekürzt."),
    ));

    let mut places = column![heading(ui, "SPEICHERORTE")].spacing(ui.gap(2));
    for (label, path) in ctx.locations {
        places = places.push(
            row![
                column![
                    ui.text(tr(label), scale.mail_body, p.text),
                    ui.text(path.display().to_string(), scale.meta, p.text_tertiary),
                ]
                .width(Length::Fill),
                small_button(
                    ui,
                    tr(OPEN_FOLDER),
                    Some(sys(SystemMsg::OpenPath(path.clone())))
                ),
            ]
            .spacing(ui.gap(2))
            .align_y(Alignment::Center),
        );
    }
    column![
        ui.text(tr("Erweitert"), scale.preview_subject, p.text),
        cache,
        log,
        places
    ]
}
