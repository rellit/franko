//! Theme aus den Design-Tokens (`docs/design/tokens.json`).
//!
//! Alle Farben, Schriftgrößen und Maße der Oberfläche kommen von hier. Widgets bekommen eine
//! [`Palette`] und lesen daraus; Farbwerte im Code sind nicht erlaubt (siehe CLAUDE.md).

use franko_core::settings::Mode;
use iced::Color;
use serde::Deserialize;

/// Die mitgelieferten Tokens, zur Compile-Zeit eingebettet.
pub const BUNDLED_TOKENS: &str = include_str!("../../../docs/design/tokens.json");

/// Fehler beim Lesen der Tokens.
#[derive(Debug)]
pub enum TokenError {
    Json(serde_json::Error),
    Color { token: &'static str, value: String },
}

impl std::error::Error for TokenError {}

impl std::fmt::Display for TokenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TokenError::Json(e) => write!(f, "tokens.json ist ungültig: {e}"),
            TokenError::Color { token, value } => {
                write!(f, "Token {token}: „{value}“ ist keine Farbe (#RRGGBB)")
            }
        }
    }
}

/// Design-Tokens, wie sie in `tokens.json` stehen.
#[derive(Debug, Clone, Deserialize)]
pub struct Tokens {
    pub color: ColorTokens,
    pub typography: Typography,
    pub space: Space,
    pub radius: Radius,
    pub size: Sizes,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorTokens {
    pub light: ModeColors,
    pub dark: ModeColors,
    pub accounts: Vec<AccountColor>,
    pub quote_levels: QuoteLevels,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AccountColor {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct QuoteLevels {
    pub light: Vec<String>,
    pub dark: Vec<String>,
}

/// Farben eines Modus. Felder, die nur im hellen Modus definiert sind, sind optional und fallen
/// auf ein anderes Token zurück (siehe [`Palette::from_tokens`]).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeColors {
    pub accent: String,
    pub accent_text: String,
    pub accent_hover: Option<String>,
    pub on_accent: String,
    pub selection: String,
    pub background: String,
    pub sidebar: String,
    pub field: String,
    pub border: String,
    pub border_soft: String,
    /// 1-px-Rahmen um Fenster mit eigener Leiste (ADR 0014).
    pub window_frame: String,
    pub text: String,
    pub text_secondary: String,
    pub text_tertiary: String,
    pub notice: String,
    pub success: String,
    pub success_background: String,
    pub warning: String,
    pub warning_text: Option<String>,
    pub warning_background: String,
    pub spell_error: Option<String>,
    pub toast_background: String,
    pub toast_text: String,
    pub toast_link: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Typography {
    pub family: String,
    pub scale: Scale,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Scale {
    pub preview_subject: TextStyle,
    pub section: TextStyle,
    pub mail_body: TextStyle,
    pub list: TextStyle,
    pub list_unread: TextStyle,
    pub meta: TextStyle,
    pub label: TextStyle,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TextStyle {
    pub size: f32,
    pub weight: u16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Space {
    pub grid: f32,
    pub gap: Vec<f32>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Radius {
    pub small: f32,
    pub medium: f32,
    pub large: f32,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    pub list_row_two_line: f32,
    pub list_row_one_line: f32,
    pub list_row_two_line_compact: f32,
    pub list_row_one_line_compact: f32,
    pub folder_row: f32,
    pub folder_row_compact: f32,
    pub account_stripe: f32,
    pub toolbar_height: f32,
    pub status_bar_height: f32,
    pub sidebar_width: f32,
    pub list_width: f32,
    pub list_height: f32,
    pub icon_small: f32,
    pub icon_regular: f32,
    pub min_target: f32,
}

impl Tokens {
    /// Liest Tokens aus JSON.
    pub fn from_json(json: &str) -> Result<Self, TokenError> {
        serde_json::from_str(json).map_err(TokenError::Json)
    }

    /// Die mitgelieferten Tokens.
    pub fn bundled() -> Result<Self, TokenError> {
        Self::from_json(BUNDLED_TOKENS)
    }

    /// Tokens für eine Dichte: Kompakt setzt die kompakten Zeilenhöhen ein. Alle Widgets lesen
    /// danach nur `list_row_*` und `folder_row`.
    pub fn with_density(&self, density: franko_core::layout::Density) -> Self {
        let mut t = self.clone();
        if density == franko_core::layout::Density::Compact {
            t.size.list_row_two_line = t.size.list_row_two_line_compact;
            t.size.list_row_one_line = t.size.list_row_one_line_compact;
            t.size.folder_row = t.size.folder_row_compact;
        }
        t
    }
}

/// Aufgelöste Farben eines Modus – das, was Widgets benutzen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub mode: Mode,
    pub accent: Color,
    pub accent_text: Color,
    pub accent_hover: Color,
    pub on_accent: Color,
    pub selection: Color,
    pub background: Color,
    pub sidebar: Color,
    pub field: Color,
    pub border: Color,
    pub border_soft: Color,
    pub window_frame: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub notice: Color,
    pub success: Color,
    pub success_background: Color,
    pub warning: Color,
    pub warning_text: Color,
    pub warning_background: Color,
    pub danger: Color,
    pub toast_background: Color,
    pub toast_text: Color,
    pub toast_link: Color,
}

/// Parst `#RRGGBB`.
pub fn parse_hex(token: &'static str, value: &str) -> Result<Color, TokenError> {
    let err = || TokenError::Color {
        token,
        value: value.to_owned(),
    };
    let hex = value.strip_prefix('#').ok_or_else(err)?;
    if hex.len() != 6 || !hex.is_ascii() {
        return Err(err());
    }
    let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| err());
    Ok(Color::from_rgb8(channel(0)?, channel(2)?, channel(4)?))
}

impl Palette {
    /// Löst die Farben eines Modus auf.
    ///
    /// Rückfälle für Tokens, die es nur im hellen Modus gibt: `accentHover` → `accent`,
    /// `warningText` → `warning`, `spellError` → `spellError` des hellen Modus.
    pub fn from_tokens(tokens: &Tokens, mode: Mode) -> Result<Self, TokenError> {
        let c = match mode {
            Mode::Light => &tokens.color.light,
            Mode::Dark => &tokens.color.dark,
        };
        let accent = parse_hex("accent", &c.accent)?;
        let warning = parse_hex("warning", &c.warning)?;
        let danger_hex = c
            .spell_error
            .as_ref()
            .or(tokens.color.light.spell_error.as_ref())
            .map(String::as_str)
            .unwrap_or(&c.warning);
        Ok(Self {
            mode,
            accent,
            accent_text: parse_hex("accentText", &c.accent_text)?,
            accent_hover: match &c.accent_hover {
                Some(v) => parse_hex("accentHover", v)?,
                None => accent,
            },
            on_accent: parse_hex("onAccent", &c.on_accent)?,
            selection: parse_hex("selection", &c.selection)?,
            background: parse_hex("background", &c.background)?,
            sidebar: parse_hex("sidebar", &c.sidebar)?,
            field: parse_hex("field", &c.field)?,
            border: parse_hex("border", &c.border)?,
            border_soft: parse_hex("borderSoft", &c.border_soft)?,
            window_frame: parse_hex("windowFrame", &c.window_frame)?,
            text: parse_hex("text", &c.text)?,
            text_secondary: parse_hex("textSecondary", &c.text_secondary)?,
            text_tertiary: parse_hex("textTertiary", &c.text_tertiary)?,
            notice: parse_hex("notice", &c.notice)?,
            success: parse_hex("success", &c.success)?,
            success_background: parse_hex("successBackground", &c.success_background)?,
            warning,
            warning_text: match &c.warning_text {
                Some(v) => parse_hex("warningText", v)?,
                None => warning,
            },
            warning_background: parse_hex("warningBackground", &c.warning_background)?,
            danger: parse_hex("spellError", danger_hex)?,
            toast_background: parse_hex("toastBackground", &c.toast_background)?,
            toast_text: parse_hex("toastText", &c.toast_text)?,
            toast_link: parse_hex("toastLink", &c.toast_link)?,
        })
    }

    /// Das Iced-Theme zu dieser Palette (für Widgets, die keinen eigenen Stil bekommen).
    pub fn iced_theme(&self) -> iced::Theme {
        let name = match self.mode {
            Mode::Light => "Franko hell",
            Mode::Dark => "Franko dunkel",
        };
        iced::Theme::custom(
            name,
            iced::theme::Palette {
                background: self.background,
                text: self.text,
                primary: self.accent,
                success: self.success,
                warning: self.warning,
                danger: self.danger,
            },
        )
    }
}

/// Beide Paletten, einmal beim Start aufgelöst.
#[derive(Debug, Clone, Copy)]
pub struct Palettes {
    pub light: Palette,
    pub dark: Palette,
}

impl Palettes {
    pub fn from_tokens(tokens: &Tokens) -> Result<Self, TokenError> {
        Ok(Self {
            light: Palette::from_tokens(tokens, Mode::Light)?,
            dark: Palette::from_tokens(tokens, Mode::Dark)?,
        })
    }

    pub fn get(&self, mode: Mode) -> Palette {
        match mode {
            Mode::Light => self.light,
            Mode::Dark => self.dark,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb8(c: Color) -> [u8; 3] {
        let [r, g, b, _] = c.into_rgba8();
        [r, g, b]
    }

    #[test]
    fn bundled_tokens_parse_for_both_modes() {
        let tokens = Tokens::bundled().unwrap();
        let p = Palettes::from_tokens(&tokens).unwrap();
        assert_eq!(rgb8(p.light.accent), [0x0B, 0x6B, 0x74]);
        assert_eq!(rgb8(p.dark.accent), [0x17, 0x7C, 0x85]);
        assert_eq!(rgb8(p.dark.accent_text), [0x7C, 0xCF, 0xD4]);
        assert_eq!(rgb8(p.light.sidebar), [0xF6, 0xF6, 0xF3]);
        assert_eq!(tokens.size.sidebar_width, 248.0);
        assert_eq!(tokens.color.accounts.len(), 8);
        assert_eq!(tokens.typography.family, "Inter");
    }

    #[test]
    fn dark_mode_fallbacks_use_other_tokens() {
        let tokens = Tokens::bundled().unwrap();
        let dark = Palette::from_tokens(&tokens, Mode::Dark).unwrap();
        assert_eq!(dark.accent_hover, dark.accent);
        assert_eq!(dark.warning_text, dark.warning);
        let light = Palette::from_tokens(&tokens, Mode::Light).unwrap();
        assert_eq!(dark.danger, light.danger);
    }

    /// Abnahmekriterium M00: Token ändern → Farbe im Theme ändert sich.
    #[test]
    fn changing_a_token_changes_the_theme() {
        let mut json: serde_json::Value = serde_json::from_str(BUNDLED_TOKENS).unwrap();
        json["color"]["light"]["accent"] = "#FF0000".into();
        json["color"]["dark"]["background"] = "#010203".into();
        let tokens = Tokens::from_json(&json.to_string()).unwrap();

        let light = Palette::from_tokens(&tokens, Mode::Light).unwrap();
        assert_eq!(rgb8(light.accent), [0xFF, 0, 0]);
        assert_eq!(rgb8(light.iced_theme().palette().primary), [0xFF, 0, 0]);

        let dark = Palette::from_tokens(&tokens, Mode::Dark).unwrap();
        assert_eq!(rgb8(dark.background), [1, 2, 3]);
        assert_eq!(rgb8(dark.iced_theme().palette().background), [1, 2, 3]);
    }

    #[test]
    fn invalid_colors_are_rejected() {
        assert!(parse_hex("x", "0B6B74").is_err());
        assert!(parse_hex("x", "#0B6B7").is_err());
        assert!(parse_hex("x", "#GGGGGG").is_err());
        assert!(parse_hex("x", "#ÄÄÄ").is_err());
        let mut json: serde_json::Value = serde_json::from_str(BUNDLED_TOKENS).unwrap();
        json["color"]["light"]["text"] = "black".into();
        let tokens = Tokens::from_json(&json.to_string()).unwrap();
        assert!(matches!(
            Palette::from_tokens(&tokens, Mode::Light),
            Err(TokenError::Color { token: "text", .. })
        ));
    }
}
