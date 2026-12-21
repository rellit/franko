//! Stilfunktionen für Widgets. Alle Farben kommen aus der [`Palette`], alle Maße aus den Tokens.

use iced::overlay::menu;
use iced::widget::{button, container, pick_list, svg, text_input};
use iced::{Background, Border, Color, Font, Theme, font};

use crate::theme::Palette;

/// Inter, mitgeliefert (OFL-1.1).
pub const INTER: Font = Font::with_name("Inter");

/// Inter halbfett (600).
pub const INTER_SEMIBOLD: Font = Font {
    weight: font::Weight::Semibold,
    ..INTER
};

/// Schrift für ein Token-Gewicht.
pub fn font_for_weight(weight: u16) -> Font {
    if weight >= 600 { INTER_SEMIBOLD } else { INTER }
}

/// Fläche in einer Farbe.
pub fn fill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// Fläche mit Textfarbe.
pub fn surface(background: Color, text: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(background)),
        text_color: Some(text),
        ..container::Style::default()
    }
}

/// Eingabefeld-ähnliche Fläche mit Rahmen.
pub fn field(p: Palette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(p.field)),
        text_color: Some(p.text_tertiary),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

/// Karte (z. B. Hinweis- oder Fehlerkasten).
pub fn card(background: Color, border: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(background)),
        border: Border {
            color: border,
            width: 1.0,
            radius: radius.into(),
        },
        ..container::Style::default()
    }
}

/// Breite des Rands um ein Drop-Ziel.
pub const DROP_BORDER: f32 = 2.0;

/// Eintrag der Ordnerleiste (Ordner, Rolle, Kontoname): wie [`nav_item`], als Ziel beim
/// Drag & Drop aber Auswahlfläche mit kräftigem Rand in Akzentfarbe – in **jedem** Zustand. Beim
/// Ziehen liegt der Zeiger über dem Knopf; ein Hover-Stil darf den Rahmen nicht übermalen (B8).
/// Der Rand liegt innerhalb der Zeile, sie springt nicht.
pub fn folder_item(
    p: Palette,
    selected: bool,
    target: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    let nav = nav_item(p, selected, radius);
    move |theme, status| {
        if !target {
            return nav(theme, status);
        }
        button::Style {
            background: Some(Background::Color(p.selection)),
            text_color: p.accent_text,
            border: Border {
                color: p.accent,
                width: DROP_BORDER,
                radius: radius.into(),
            },
            ..button::Style::default()
        }
    }
}

/// Primärknopf (Petrol).
pub fn primary_button(p: Palette, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            _ => p.accent,
        };
        // Auch ohne Funktion (Platzhalter bis M10) in Akzentfarbe, wie im Design.
        button::Style {
            background: Some(Background::Color(background)),
            text_color: p.on_accent,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Knopf für eine endgültige Aktion (Konto entfernen) in der Warnfarbe.
pub fn danger_button(p: Palette, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => Color {
                a: 0.85,
                ..p.danger
            },
            _ => p.danger,
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: p.on_accent,
            border: Border {
                radius: radius.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// Sekundärknopf mit Rahmen.
pub fn secondary_button(
    p: Palette,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(match status {
            button::Status::Hovered | button::Status::Pressed => p.field,
            _ => p.background,
        })),
        text_color: if status == button::Status::Disabled {
            p.text_tertiary
        } else {
            p.text
        },
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        ..button::Style::default()
    }
}

/// Flacher Knopf (Aktionsleiste, Icon-Knöpfe).
pub fn flat_button(p: Palette, radius: f32) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: match status {
            button::Status::Hovered | button::Status::Pressed => Some(Background::Color(p.field)),
            _ => None,
        },
        text_color: match status {
            button::Status::Disabled => p.text_tertiary,
            _ => p.text_secondary,
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Farbfeld (Kontofarbe): runder Knopf in der Farbe, gewählt mit Ring in Textfarbe.
pub fn swatch(
    p: Palette,
    color: Color,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: Some(Background::Color(color)),
        text_color: p.on_accent,
        border: Border {
            radius: 14.0.into(),
            width: if selected || matches!(status, button::Status::Hovered) {
                2.0
            } else {
                0.0
            },
            color: if selected { p.text } else { p.border },
        },
        ..button::Style::default()
    }
}

/// Eintrag in einer Navigation (Ordnerleiste, Einstellungen).
pub fn nav_item(
    p: Palette,
    selected: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: if selected {
            Some(Background::Color(p.selection))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(p.border_soft))
                }
                _ => None,
            }
        },
        text_color: if selected { p.accent_text } else { p.text },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Filter-Chip über der Liste.
pub fn chip(p: Palette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: if selected {
            Some(Background::Color(p.selection))
        } else if matches!(status, button::Status::Hovered) {
            Some(Background::Color(p.field))
        } else {
            None
        },
        text_color: if selected {
            p.accent_text
        } else {
            p.text_secondary
        },
        border: Border {
            radius: 999.0.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// Icon in einer Farbe.
pub fn icon_color(color: Color) -> impl Fn(&Theme, svg::Status) -> svg::Style {
    move |_, _| svg::Style { color: Some(color) }
}

/// Textfeld.
pub fn input(p: Palette, radius: f32) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused { .. } => p.accent,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(match status {
                text_input::Status::Disabled => p.field,
                _ => p.background,
            }),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: radius.into(),
            },
            icon: p.text_tertiary,
            placeholder: p.text_tertiary,
            value: p.text,
            selection: p.selection,
        }
    }
}

/// Eingabe ohne eigenen Rahmen, in einem Feld-Container (Suchfeld).
pub fn bare_input(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: p.text_tertiary,
        placeholder: p.text_tertiary,
        value: p.text,
        selection: p.selection,
    }
}

/// Auswahlliste im Stil der Eingabefelder.
pub fn select(p: Palette, radius: f32) -> impl Fn(&Theme, pick_list::Status) -> pick_list::Style {
    move |_, status| pick_list::Style {
        text_color: p.text,
        placeholder_color: p.text_tertiary,
        handle_color: p.text_secondary,
        background: Background::Color(p.background),
        border: Border {
            color: match status {
                pick_list::Status::Active => p.border,
                _ => p.accent,
            },
            width: 1.0,
            radius: radius.into(),
        },
    }
}

/// Aufgeklapptes Menü einer Auswahlliste.
pub fn menu(p: Palette, radius: f32) -> impl Fn(&Theme) -> menu::Style {
    move |_| menu::Style {
        background: Background::Color(p.background),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: radius.into(),
        },
        text_color: p.text,
        selected_text_color: p.text,
        selected_background: Background::Color(p.selection),
        shadow: iced::Shadow::default(),
    }
}

/// Zeile der Nachrichtenliste (ausgewählt: Auswahlfarbe).
pub fn list_row(p: Palette, selected: bool) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: selected.then_some(Background::Color(p.selection)),
        text_color: Some(p.text),
        ..container::Style::default()
    }
}

/// Umschalter im Mailkopf („Details“, „Quelltext“): flach, aktiv in Auswahlfarbe.
pub fn toggle_button(
    p: Palette,
    active: bool,
    radius: f32,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| button::Style {
        background: if active {
            Some(Background::Color(p.selection))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(p.border_soft))
                }
                _ => None,
            }
        },
        text_color: if active {
            p.accent_text
        } else {
            p.text_secondary
        },
        border: Border {
            radius: radius.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}
