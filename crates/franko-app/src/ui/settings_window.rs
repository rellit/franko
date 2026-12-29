//! Einstellungsfenster: Seiten wie in der Anwenderhilfe (`referenz/einstellungen.md`) –
//! Allgemein, Darstellung, Lesen, Schreiben, Signaturen, Kontakte, Aktionsleiste, Tastenkürzel,
//! Erweitert und je Konto „Konto“ und „Sonderordner“.

use franko_core::external::ExternalContent;
use franko_core::i18n::{Language, tr, tr_dyn};
use franko_core::settings::{ColorScheme, MarkRead, Preferred, Settings};
use iced::widget::{button, column, container, row, scrollable};
use iced::{Alignment, Element, Length};

use super::{Ui, style};
use crate::app::{Message, ThreadMsg};
use crate::icons::Icon;

/// Seiten des Einstellungsfensters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// Infobereich (M14).
    General,
    #[default]
    Appearance,
    Reading,
    /// Eigene Verschiebe-Knöpfe (M08).
    Toolbar,
    /// Sonderordner eines Kontos (Index).
    Folders(usize),
    /// Schreiben (M10).
    Writing,
    /// Konto: Kopie in Gesendet, Editor-Modus der Identitäten (M10).
    Account(usize),
    /// Signaturen (M11).
    Signatures,
    /// Kontakte (ADR 0015).
    Contacts,
    /// Schlüssel & Zertifikate (M12).
    Keys,
    /// Tastenkürzel ändern (M14).
    Shortcuts,
    /// Cache, Protokoll, Speicherorte (M14).
    Advanced,
}

impl Page {
    /// Seiten, die nicht von einem Konto abhängen, in der Reihenfolge der Navigation.
    pub const FIXED: [Page; 10] = [
        Page::General,
        Page::Appearance,
        Page::Reading,
        Page::Writing,
        Page::Signatures,
        Page::Keys,
        Page::Contacts,
        Page::Toolbar,
        Page::Shortcuts,
        Page::Advanced,
    ];
}

/// Breite der Navigation: „Schlüssel & Zertifikate“ passt auch fett in eine Zeile.
pub const NAV_WIDTH: f32 = 256.0;

/// Id des Inhalts der gewählten Seite (Tests messen seine Breite).
pub const PAGE: &str = "einstellungen-seite";

/// Beschriftung „Fensterleiste des Systems“ (auch für Tests).
pub const SYSTEM_TITLEBAR: &str = "Fensterleiste des Systems verwenden";

/// Beschriftung „Kopie in Gesendet ablegen“ (auch für Tests).
pub const SAVE_SENT_COPY: &str = "Kopie in Gesendet ablegen";

/// Beschriftungen der Optionen „Als gelesen markieren“ (auch für Tests).
pub const MARK_READ_OPTIONS: [(&str, MarkRead); 4] = [
    ("Sofort beim Anzeigen", MarkRead::Immediately),
    ("Nach 2 Sekunden", MarkRead::AfterSeconds(2)),
    ("Nach 5 Sekunden", MarkRead::AfterSeconds(5)),
    ("Nie automatisch", MarkRead::Never),
];

/// Beschriftungen „Bevorzugte Fassung“.
pub const PREFER_OPTIONS: [(&str, Preferred); 2] =
    [("HTML", Preferred::Html), ("Nur Text", Preferred::Text)];

/// Beschriftungen „Externe Inhalte“.
pub const EXTERNAL_OPTIONS: [(&str, ExternalContent); 3] = [
    ("Nie automatisch", ExternalContent::Never),
    (
        "Vertrauenswürdige Absender",
        ExternalContent::TrustedSenders,
    ),
    ("Immer", ExternalContent::Always),
];

/// Beschriftungen „Konversationen“.
pub const THREADS_DEFAULT: &str = "Mails als Konversationen zeigen";
pub const OWN_REPLIES: &str = "Eigene Antworten in Konversationen zeigen";

/// Hinweis, wenn nichts freigegeben ist.
pub const NO_APPROVALS: &str =
    "Noch keine Freigaben – sie entstehen über die Leiste in einer Mail.";

/// Inhalt des Einstellungsfensters. `folders`: was die Seite „Sonderordner“ zusätzlich braucht.
pub fn view<'a>(
    ui: Ui<'a>,
    settings: &'a Settings,
    page: Page,
    folders: super::roles_page::Context<'a>,
) -> Element<'a, Message> {
    let p = ui.p;
    let t = ui.t;
    let scale = &t.typography.scale;
    let scheme = settings.appearance.color_scheme;
    let mark_read = settings.reading.mark_read;

    let item = move |icon: Icon, label: &'a str, selected: bool, message: Message| {
        let color = if selected { p.accent_text } else { p.text };
        button(
            container(
                row![
                    ui.icon(
                        icon,
                        t.size.icon_regular,
                        if selected {
                            p.accent_text
                        } else {
                            p.text_secondary
                        }
                    ),
                    ui.text(
                        label,
                        if selected {
                            scale.list_unread
                        } else {
                            scale.list
                        },
                        color
                    )
                    // Nie zweizeilig: Die Zeile ist fest hoch, der Text ragte sonst heraus.
                    .wrapping(iced::widget::text::Wrapping::None),
                ]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
            )
            .clip(true)
            .center_y(Length::Fill),
        )
        .width(Length::Fill)
        .height(t.size.folder_row)
        .padding([0.0, ui.gap(2)])
        .on_press(message)
        .style(style::nav_item(p, selected, t.radius.medium))
    };
    let entry = move |icon: Icon, label: &'a str, target: Page| {
        item(icon, label, page == target, Message::SettingsPage(target))
    };
    let mut nav = column![
        container(
            ui.text(tr("Einstellungen"), scale.section, p.text)
                .size(17.0)
        )
        .padding([ui.gap(3), ui.gap(2)]),
        entry(Icon::SlidersHorizontal, tr("Allgemein"), Page::General),
        entry(Icon::Monitor, tr("Darstellung"), Page::Appearance),
        entry(Icon::MailOpen, tr("Lesen"), Page::Reading),
        entry(Icon::SquarePen, tr("Schreiben"), Page::Writing),
        entry(
            Icon::FilePenLine,
            tr(super::signatures_page::TITLE),
            Page::Signatures
        ),
        entry(Icon::KeyRound, tr(super::keys_page::TITLE), Page::Keys),
        entry(
            Icon::BookUser,
            tr(super::contacts_page::TITLE),
            Page::Contacts
        ),
        entry(Icon::List, tr(super::toolbar_page::TITLE), Page::Toolbar),
        entry(Icon::Keyboard, tr("Tastenkürzel"), Page::Shortcuts),
        entry(Icon::HardDrive, tr("Erweitert"), Page::Advanced),
    ]
    .spacing(2)
    .padding(iced::Padding {
        top: 0.0,
        right: ui.gap(2),
        bottom: ui.gap(2),
        left: ui.gap(2),
    });
    if !settings.accounts.is_empty() {
        nav = nav.push(
            container(ui.text(tr("KONTEN"), scale.label, p.text_tertiary)).padding(iced::Padding {
                top: ui.gap(3),
                right: ui.gap(2),
                bottom: ui.gap(1),
                left: ui.gap(2),
            }),
        );
        for (i, account) in settings.accounts.iter().enumerate() {
            nav = nav.push(
                container(ui.text(account.display_name.as_str(), scale.list_unread, p.text))
                    .padding([ui.gap(1), ui.gap(2)]),
            );
            nav = nav.push(entry(Icon::User, tr("Konto"), Page::Account(i)));
            nav = nav.push(entry(
                Icon::Folder,
                tr(super::roles_page::TITLE),
                Page::Folders(i),
            ));
        }
    }

    // Eigene Optionszeile statt `radio`: Iceds Radio gibt seine Beschriftung nicht an
    // Widget-Operationen weiter (Tests, später Barrierefreiheit); so ist die ganze Zeile klickbar.
    let option = move |label: &'a str, selected: bool, message: Message| {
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
            row![dot, ui.text(label, scale.mail_body, p.text)]
                .spacing(ui.gap(2))
                .align_y(Alignment::Center),
        )
        .padding([ui.gap(0), ui.gap(1)])
        .on_press(message)
        .style(style::flat_button(p, t.radius.small))
    };
    // Ankreuzfeld als ganze klickbare Zeile (wie `option`).
    let check = move |label: &'a str, on: bool, message: Message| {
        let mark: Element<'a, Message> = if on {
            ui.icon(Icon::Check, 12.0, p.on_accent).into()
        } else {
            iced::widget::space().into()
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
    let choice = move |label: &'a str, value: ColorScheme| {
        option(label, value == scheme, Message::ColorSchemeSelected(value))
    };

    let system = folders.system;
    let content = match page {
        Page::General => super::system_pages::general(ui, settings, system),
        Page::Shortcuts => super::system_pages::shortcuts(ui, settings, system),
        Page::Advanced => super::system_pages::advanced(ui, settings, system),
        Page::Folders(i) => super::roles_page::view(ui, settings, i, folders),
        Page::Keys => match folders.keys {
            Some(keys) => column![super::keys_page::view(
                ui,
                &settings.accounts,
                &settings.crypto,
                keys
            )],
            None => column![],
        },
        Page::Signatures => match folders.signatures {
            Some(editor) => column![super::signatures_page::view(
                ui,
                &settings.signatures,
                editor
            )],
            None => column![],
        },
        Page::Contacts => match folders.contacts {
            Some(contacts) => column![super::contacts_page::view(
                ui,
                contacts,
                settings.contacts.system_address_books,
                folders.system.flatpak,
                folders.keys.and_then(|k| k.crypto),
            )],
            None => column![],
        },
        Page::Writing => {
            let mut delay = column![
                ui.text(tr("SENDEN VERZÖGERN"), scale.label, p.text_tertiary),
                ui.text(
                    tr("Solange die Frist läuft, holt „Rückgängig“ die Mail zurück ins Verfassen-Fenster."),
                    scale.meta,
                    p.text_tertiary,
                ),
            ]
            .spacing(ui.gap(2));
            for seconds in franko_core::settings::SEND_DELAYS {
                // `option` braucht eine Beschriftung, die so lange lebt wie die Seite.
                let label: &'a str = match seconds {
                    0 => tr("Aus"),
                    5 => tr("5 Sekunden"),
                    10 => tr("10 Sekunden"),
                    20 => tr("20 Sekunden"),
                    _ => tr("30 Sekunden"),
                };
                delay = delay.push(option(
                    label,
                    settings.writing.send_delay == seconds,
                    Message::SendDelaySelected(seconds),
                ));
            }
            let mut page = column![
                ui.text(tr("Schreiben"), scale.preview_subject, p.text),
                delay,
                super::system_pages::writing_checks(ui, settings),
            ];
            if let Some(spell) = folders.spell {
                page = page
                    .push(super::dictionary_page::check_view(ui, spell))
                    .push(super::dictionary_page::view(ui, spell));
            }
            page
        }
        Page::Account(i) => match settings.accounts.get(i) {
            None => column![],
            Some(account) => {
                let id = account.id.clone();
                let sent = column![
                    ui.text(tr("GESENDET"), scale.label, p.text_tertiary),
                    check(
                        tr(SAVE_SENT_COPY),
                        account.save_sent_copy,
                        Message::SaveSentCopy(id.clone(), !account.save_sent_copy),
                    ),
                    ui.text(
                        tr("Abschalten, wenn der Server selbst eine Kopie ablegt – sonst liegt jede Mail doppelt in Gesendet."),
                        scale.meta,
                        p.text_tertiary,
                    ),
                ]
                .spacing(ui.gap(2));
                let mut modes =
                    column![ui.text(tr("EDITOR-MODUS NEUER MAILS"), scale.label, p.text_tertiary)]
                        .spacing(ui.gap(2));
                for (n, identity) in account.identities.iter().enumerate() {
                    modes =
                        modes.push(ui.text(identity.address.as_str(), scale.list_unread, p.text));
                    for (label, mode) in [
                        (tr("Nur Text"), franko_core::account::EditorMode::Plain),
                        (
                            tr("Formatiert"),
                            franko_core::account::EditorMode::Formatted,
                        ),
                    ] {
                        modes = modes.push(option(
                            label,
                            identity.editor == mode,
                            Message::IdentityEditor(id.clone(), n, mode),
                        ));
                    }
                }
                // Kontofarbe: acht Felder aus den Design-Tokens.
                let mut swatches = row![].spacing(ui.gap(2));
                for (n, token) in t.color.accounts.iter().enumerate() {
                    let color = super::main_window::account_color(ui, n);
                    let selected = account.color == n;
                    let name = token.name.as_str();
                    swatches = swatches.push(
                        ui.tip(
                            button(
                                container(if selected {
                                    Element::from(ui.icon(Icon::Check, 14.0, p.on_accent))
                                } else {
                                    iced::widget::space().into()
                                })
                                .center(28),
                            )
                            .padding(0)
                            .on_press(Message::AccountColor(id.clone(), n))
                            .style(style::swatch(p, color, selected)),
                            tr_dyn(name),
                        ),
                    );
                }
                let colors = column![
                    ui.text(tr("KONTOFARBE"), scale.label, p.text_tertiary),
                    swatches,
                ]
                .spacing(ui.gap(2));
                column![
                    super::system_pages::account_name(
                        ui,
                        account,
                        (i, settings.accounts.len()),
                        system
                    ),
                    super::system_pages::unsubscribed(ui, account, i, system),
                    colors,
                    super::system_pages::account(ui, account, system),
                    sent,
                    modes,
                    super::identities::view(
                        ui,
                        settings,
                        i,
                        folders.spell_languages,
                        folders.identity_removed,
                    ),
                ]
            }
        },
        Page::Toolbar => {
            static NO_FOLDERS: std::collections::BTreeMap<
                franko_core::account::AccountId,
                Vec<franko_store::Folder>,
            > = std::collections::BTreeMap::new();
            let ctx = folders.toolbar.unwrap_or(super::toolbar_page::Context {
                folders: &NO_FOLDERS,
                open: None,
                icon_search: "",
            });
            super::toolbar_page::view(ui, settings, ctx)
        }
        Page::Appearance => {
            use crate::app::LayoutMsg;
            use franko_core::layout::{AccountGap, Density, FolderPane, ListRows, ReadingPane};
            let language = settings.appearance.language;
            let speak = move |label: &'a str, value: Language| {
                option(label, value == language, Message::LanguageSelected(value))
            };
            let a = &settings.appearance;
            let mut folders = column![ui.text(tr("ORDNERLEISTE"), scale.label, p.text_tertiary)]
                .spacing(ui.gap(2));
            for value in FolderPane::ALL {
                folders = folders.push(option(
                    tr(value.label()),
                    a.folder_pane == value,
                    Message::Layout(LayoutMsg::FolderPane(value)),
                ));
            }
            let mut reading =
                column![ui.text(tr("LISTE UND VORSCHAU"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(2));
            for value in ReadingPane::ALL {
                reading = reading.push(option(
                    tr(value.label()),
                    a.reading_pane == value,
                    Message::Layout(LayoutMsg::ReadingPane(value)),
                ));
            }
            let mut rows = column![ui.text(tr("LISTENZEILEN"), scale.label, p.text_tertiary)]
                .spacing(ui.gap(2));
            for value in ListRows::ALL {
                rows = rows.push(option(
                    tr(value.label()),
                    a.list_rows == value,
                    Message::Layout(LayoutMsg::ListRows(value)),
                ));
            }
            let mut density =
                column![ui.text(tr("DICHTE"), scale.label, p.text_tertiary)].spacing(ui.gap(2));
            for value in Density::ALL {
                density = density.push(option(
                    tr(value.label()),
                    a.density == value,
                    Message::Layout(LayoutMsg::Density(value)),
                ));
            }
            let mut account_gap =
                column![ui.text(tr("ABSTAND ZWISCHEN KONTEN"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(2));
            for value in AccountGap::ALL {
                account_gap = account_gap.push(option(
                    tr(value.label()),
                    a.account_gap == value,
                    Message::Layout(LayoutMsg::AccountGap(value)),
                ));
            }
            column![
                ui.text(tr("Darstellung"), scale.preview_subject, p.text),
                column![
                    ui.text(tr("FARBSCHEMA"), scale.label, p.text_tertiary),
                    choice(tr("Wie das System"), ColorScheme::System),
                    choice(tr("Hell"), ColorScheme::Light),
                    choice(tr("Dunkel"), ColorScheme::Dark),
                ]
                .spacing(ui.gap(2)),
                column![
                    ui.text(tr("SPRACHE"), scale.label, p.text_tertiary),
                    speak(tr("Wie das System"), Language::System),
                    // Sprachnamen in ihrer eigenen Sprache, nicht übersetzt.
                    speak("Deutsch", Language::German),
                    speak("English", Language::English),
                ]
                .spacing(ui.gap(2)),
                column![
                    ui.text(tr("FENSTERLEISTE"), scale.label, p.text_tertiary),
                    check(
                        tr(SYSTEM_TITLEBAR),
                        settings.appearance.system_titlebar,
                        Message::SystemTitlebar(!settings.appearance.system_titlebar),
                    ),
                    ui.text(
                        tr("Aus: Franko zeichnet eine eigene Leiste mit Minimieren, Maximieren und Schließen."),
                        scale.meta,
                        p.text_tertiary,
                    ),
                ]
                .spacing(ui.gap(2)),
                folders,
                account_gap,
                reading,
                rows,
                density,
            ]
        }
        Page::Reading => {
            let mut marks =
                column![ui.text(tr("ALS GELESEN MARKIEREN"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(2));
            for (label, value) in MARK_READ_OPTIONS {
                marks = marks.push(option(
                    tr(label),
                    mark_read == value,
                    Message::MarkReadSelected(value),
                ));
            }
            let font = column![
                ui.text(tr("SCHRIFT FÜR TEXTMAILS"), scale.label, p.text_tertiary),
                option(
                    "Proportional",
                    !settings.reading.monospace,
                    Message::MonospaceSelected(false)
                ),
                option(
                    tr("Feste Zeichenbreite"),
                    settings.reading.monospace,
                    Message::MonospaceSelected(true)
                ),
            ]
            .spacing(ui.gap(2));
            let mut prefer =
                column![ui.text(tr("BEVORZUGTE FASSUNG"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(2));
            for (label, value) in PREFER_OPTIONS {
                prefer = prefer.push(option(
                    tr(label),
                    settings.reading.prefer == value,
                    Message::PreferSelected(value),
                ));
            }
            let mut external =
                column![ui.text(tr("EXTERNE INHALTE"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(2));
            for (label, value) in EXTERNAL_OPTIONS {
                external = external.push(option(
                    tr(label),
                    settings.reading.external == value,
                    Message::ExternalSelected(value),
                ));
            }
            external = external.push(ui.text(
                tr("Im Spam lädt Franko nie automatisch."),
                scale.meta,
                p.text_tertiary,
            ));
            let approved = &settings.reading.approved;
            let mut list =
                column![ui.text(tr("FREIGEGEBENE ABSENDER"), scale.label, p.text_tertiary)]
                    .spacing(ui.gap(1));
            let entries = approved
                .senders
                .iter()
                .map(|s| (s.clone(), s.clone()))
                .chain(
                    approved
                        .domains
                        .iter()
                        .map(|d| (format!("@{d}"), d.clone())),
                );
            let mut any = false;
            for (label, entry) in entries {
                any = true;
                list = list.push(
                    row![
                        ui.text(label, scale.mail_body, p.text).width(Length::Fill),
                        ui.tip(
                            button(ui.icon(Icon::X, t.size.icon_small, p.text_secondary))
                                .padding(ui.gap(1))
                                .on_press(Message::ApprovalRemoved(entry))
                                .style(style::flat_button(p, t.radius.small)),
                            tr("Freigabe entfernen"),
                        ),
                    ]
                    .spacing(ui.gap(2))
                    .align_y(Alignment::Center),
                );
            }
            if !any {
                list = list.push(ui.text(tr(NO_APPROVALS), scale.meta, p.text_tertiary));
            }
            let threads = column![
                ui.text(tr("KONVERSATIONEN"), scale.label, p.text_tertiary),
                check(
                    tr(THREADS_DEFAULT),
                    settings.reading.threads,
                    Message::Thread(ThreadMsg::Default(!settings.reading.threads)),
                ),
                check(
                    tr(OWN_REPLIES),
                    settings.reading.own_replies,
                    Message::Thread(ThreadMsg::OwnReplies(!settings.reading.own_replies)),
                ),
                ui.text(
                    tr("Für einzelne Ordner: Rechtsklick auf den Ordner → „Als Konversationen anzeigen“."),
                    scale.meta,
                    p.text_tertiary,
                ),
            ]
            .spacing(ui.gap(2));
            column![
                ui.text(tr("Lesen"), scale.preview_subject, p.text),
                marks,
                prefer,
                font,
                threads,
                external,
                list
            ]
        }
    };
    // Volle Breite für jede Seite: Ohne verlangte Breite schrumpfte eine Seite aus lauter
    // Optionen (Darstellung, Lesen) auf ihren Inhalt, samt Scrollleiste mitten im Fenster.
    let body = container(content.spacing(ui.gap(4)).padding(ui.gap(5)))
        .id(PAGE)
        .width(Length::Fill);

    // Hilfe und „Über Franko“ stehen unten fest unter den Konten; die Seiten darüber rollen,
    // wenn viele Konten nicht mehr in das Fenster passen.
    let footer = column![
        item(
            Icon::CircleHelp,
            tr(super::main_window::HELP),
            false,
            Message::Help(crate::help::Topic::Settings(page)),
        ),
        item(
            Icon::Info,
            tr(super::main_window::ABOUT),
            false,
            Message::About(crate::app::AboutMsg::Open),
        ),
    ]
    .spacing(2)
    .padding(ui.gap(2));
    let sidebar = column![
        ui.grip(scrollable(nav).width(Length::Fill).height(Length::Fill)),
        ui.hline_soft(),
        footer,
    ];

    row![
        container(sidebar)
            .width(NAV_WIDTH)
            .height(Length::Fill)
            .style(style::surface(p.sidebar, p.text)),
        ui.vline(),
        container(ui.grip(scrollable(body).width(Length::Fill).height(Length::Fill)))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style::surface(p.background, p.text)),
    ]
    .into()
}
