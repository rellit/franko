//! Lucide-Icons als SVG (ISC), eingebettet per `include_bytes!`.
//!
//! Die Farbe setzt der Stil des Widgets, nicht die SVG-Datei (siehe `assets/icons/README.md`).

use std::sync::OnceLock;

use iced::widget::svg;

/// Alle mitgelieferten Icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Archive,
    ArrowUpDown,
    Check,
    ChevronDown,
    ChevronLeft,
    ChevronRight,
    ChevronUp,
    CircleCheck,
    Clock,
    Code,
    Download,
    Ellipsis,
    ExternalLink,
    Eye,
    EyeOff,
    FilePenLine,
    Folder,
    FolderOpen,
    Forward,
    Inbox,
    KeyRound,
    Layers,
    List,
    Lock,
    Mail,
    MailOpen,
    Monitor,
    Moon,
    Paperclip,
    Plus,
    ReceiptText,
    RefreshCw,
    Reply,
    ReplyAll,
    Search,
    Send,
    Server,
    Settings,
    ShieldAlert,
    ShieldCheck,
    SquarePen,
    Star,
    Sun,
    Trash2,
    TriangleAlert,
    User,
    WifiOff,
    X,
    Minus,
    Square,
    Copy,
    UserPlus,
    BookUser,
    Upload,
    CircleHelp,
    Info,
    Globe,
    Bug,
    Bell,
    Keyboard,
    SlidersHorizontal,
    HardDrive,
    ShieldX,
    LockOpen,
    Key,
    Image,
    Link,
}

impl Icon {
    /// Alle Icons, z. B. für Tests und die spätere Icon-Auswahl der Verschiebe-Knöpfe.
    pub const ALL: [Icon; 67] = [
        Icon::Archive,
        Icon::ArrowUpDown,
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronUp,
        Icon::CircleCheck,
        Icon::Clock,
        Icon::Code,
        Icon::Download,
        Icon::Ellipsis,
        Icon::ExternalLink,
        Icon::Eye,
        Icon::EyeOff,
        Icon::FilePenLine,
        Icon::Folder,
        Icon::FolderOpen,
        Icon::Forward,
        Icon::Inbox,
        Icon::KeyRound,
        Icon::Layers,
        Icon::List,
        Icon::Lock,
        Icon::Mail,
        Icon::MailOpen,
        Icon::Monitor,
        Icon::Moon,
        Icon::Paperclip,
        Icon::Plus,
        Icon::ReceiptText,
        Icon::RefreshCw,
        Icon::Reply,
        Icon::ReplyAll,
        Icon::Search,
        Icon::Send,
        Icon::Server,
        Icon::Settings,
        Icon::ShieldAlert,
        Icon::ShieldCheck,
        Icon::SquarePen,
        Icon::Star,
        Icon::Sun,
        Icon::Trash2,
        Icon::TriangleAlert,
        Icon::User,
        Icon::WifiOff,
        Icon::X,
        Icon::Minus,
        Icon::Square,
        Icon::Copy,
        Icon::UserPlus,
        Icon::BookUser,
        Icon::Upload,
        Icon::CircleHelp,
        Icon::Info,
        Icon::Globe,
        Icon::Bug,
        Icon::Bell,
        Icon::Keyboard,
        Icon::SlidersHorizontal,
        Icon::HardDrive,
        Icon::ShieldX,
        Icon::LockOpen,
        Icon::Key,
        Icon::Image,
        Icon::Link,
    ];

    /// SVG-Quelltext.
    pub fn bytes(self) -> &'static [u8] {
        match self {
            Icon::Archive => include_bytes!("../assets/icons/archive.svg"),
            Icon::Check => include_bytes!("../assets/icons/check.svg"),
            Icon::ChevronDown => include_bytes!("../assets/icons/chevron-down.svg"),
            Icon::ChevronRight => include_bytes!("../assets/icons/chevron-right.svg"),
            Icon::CircleCheck => include_bytes!("../assets/icons/circle-check.svg"),
            Icon::Clock => include_bytes!("../assets/icons/clock.svg"),
            Icon::Ellipsis => include_bytes!("../assets/icons/ellipsis.svg"),
            Icon::ExternalLink => include_bytes!("../assets/icons/external-link.svg"),
            Icon::Eye => include_bytes!("../assets/icons/eye.svg"),
            Icon::EyeOff => include_bytes!("../assets/icons/eye-off.svg"),
            Icon::FilePenLine => include_bytes!("../assets/icons/file-pen-line.svg"),
            Icon::Folder => include_bytes!("../assets/icons/folder.svg"),
            Icon::FolderOpen => include_bytes!("../assets/icons/folder-open.svg"),
            Icon::Forward => include_bytes!("../assets/icons/forward.svg"),
            Icon::Inbox => include_bytes!("../assets/icons/inbox.svg"),
            Icon::KeyRound => include_bytes!("../assets/icons/key-round.svg"),
            Icon::Layers => include_bytes!("../assets/icons/layers.svg"),
            Icon::Lock => include_bytes!("../assets/icons/lock.svg"),
            Icon::Mail => include_bytes!("../assets/icons/mail.svg"),
            Icon::MailOpen => include_bytes!("../assets/icons/mail-open.svg"),
            Icon::Monitor => include_bytes!("../assets/icons/monitor.svg"),
            Icon::Moon => include_bytes!("../assets/icons/moon.svg"),
            Icon::Paperclip => include_bytes!("../assets/icons/paperclip.svg"),
            Icon::Plus => include_bytes!("../assets/icons/plus.svg"),
            Icon::ReceiptText => include_bytes!("../assets/icons/receipt-text.svg"),
            Icon::RefreshCw => include_bytes!("../assets/icons/refresh-cw.svg"),
            Icon::Reply => include_bytes!("../assets/icons/reply.svg"),
            Icon::ReplyAll => include_bytes!("../assets/icons/reply-all.svg"),
            Icon::Search => include_bytes!("../assets/icons/search.svg"),
            Icon::Send => include_bytes!("../assets/icons/send.svg"),
            Icon::Server => include_bytes!("../assets/icons/server.svg"),
            Icon::Settings => include_bytes!("../assets/icons/settings.svg"),
            Icon::ShieldAlert => include_bytes!("../assets/icons/shield-alert.svg"),
            Icon::ShieldCheck => include_bytes!("../assets/icons/shield-check.svg"),
            Icon::SquarePen => include_bytes!("../assets/icons/square-pen.svg"),
            Icon::Star => include_bytes!("../assets/icons/star.svg"),
            Icon::Sun => include_bytes!("../assets/icons/sun.svg"),
            Icon::Trash2 => include_bytes!("../assets/icons/trash-2.svg"),
            Icon::TriangleAlert => include_bytes!("../assets/icons/triangle-alert.svg"),
            Icon::User => include_bytes!("../assets/icons/user.svg"),
            Icon::WifiOff => include_bytes!("../assets/icons/wifi-off.svg"),
            Icon::ArrowUpDown => include_bytes!("../assets/icons/arrow-up-down.svg"),
            Icon::ChevronLeft => include_bytes!("../assets/icons/chevron-left.svg"),
            Icon::ChevronUp => include_bytes!("../assets/icons/chevron-up.svg"),
            Icon::Code => include_bytes!("../assets/icons/code.svg"),
            Icon::Download => include_bytes!("../assets/icons/download.svg"),
            Icon::List => include_bytes!("../assets/icons/list.svg"),
            Icon::X => include_bytes!("../assets/icons/x.svg"),
            Icon::Minus => include_bytes!("../assets/icons/minus.svg"),
            Icon::Square => include_bytes!("../assets/icons/square.svg"),
            Icon::Copy => include_bytes!("../assets/icons/copy.svg"),
            Icon::UserPlus => include_bytes!("../assets/icons/user-plus.svg"),
            Icon::BookUser => include_bytes!("../assets/icons/book-user.svg"),
            Icon::Upload => include_bytes!("../assets/icons/upload.svg"),
            Icon::CircleHelp => include_bytes!("../assets/icons/circle-help.svg"),
            Icon::Info => include_bytes!("../assets/icons/info.svg"),
            Icon::Globe => include_bytes!("../assets/icons/globe.svg"),
            Icon::Bug => include_bytes!("../assets/icons/bug.svg"),
            Icon::Bell => include_bytes!("../assets/icons/bell.svg"),
            Icon::Keyboard => include_bytes!("../assets/icons/keyboard.svg"),
            Icon::SlidersHorizontal => include_bytes!("../assets/icons/sliders-horizontal.svg"),
            Icon::HardDrive => include_bytes!("../assets/icons/hard-drive.svg"),
            Icon::ShieldX => include_bytes!("../assets/icons/shield-x.svg"),
            Icon::LockOpen => include_bytes!("../assets/icons/lock-open.svg"),
            Icon::Key => include_bytes!("../assets/icons/key.svg"),
            Icon::Image => include_bytes!("../assets/icons/image.svg"),
            Icon::Link => include_bytes!("../assets/icons/link.svg"),
        }
    }

    /// Name wie in Lucide (`folder`, `trash-2`): so steht das Icon eines Verschiebe-Knopfs in den
    /// Einstellungen.
    pub fn name(self) -> &'static str {
        match self {
            Icon::Archive => "archive",
            Icon::Check => "check",
            Icon::ChevronDown => "chevron-down",
            Icon::ChevronRight => "chevron-right",
            Icon::CircleCheck => "circle-check",
            Icon::Clock => "clock",
            Icon::Ellipsis => "ellipsis",
            Icon::ExternalLink => "external-link",
            Icon::Eye => "eye",
            Icon::EyeOff => "eye-off",
            Icon::FilePenLine => "file-pen-line",
            Icon::Folder => "folder",
            Icon::FolderOpen => "folder-open",
            Icon::Forward => "forward",
            Icon::Inbox => "inbox",
            Icon::KeyRound => "key-round",
            Icon::Layers => "layers",
            Icon::Lock => "lock",
            Icon::Mail => "mail",
            Icon::MailOpen => "mail-open",
            Icon::Monitor => "monitor",
            Icon::Moon => "moon",
            Icon::Paperclip => "paperclip",
            Icon::Plus => "plus",
            Icon::ReceiptText => "receipt-text",
            Icon::RefreshCw => "refresh-cw",
            Icon::Reply => "reply",
            Icon::ReplyAll => "reply-all",
            Icon::Search => "search",
            Icon::Send => "send",
            Icon::Server => "server",
            Icon::Settings => "settings",
            Icon::ShieldAlert => "shield-alert",
            Icon::ShieldCheck => "shield-check",
            Icon::SquarePen => "square-pen",
            Icon::Star => "star",
            Icon::Sun => "sun",
            Icon::Trash2 => "trash-2",
            Icon::TriangleAlert => "triangle-alert",
            Icon::User => "user",
            Icon::WifiOff => "wifi-off",
            Icon::ArrowUpDown => "arrow-up-down",
            Icon::ChevronLeft => "chevron-left",
            Icon::ChevronUp => "chevron-up",
            Icon::Code => "code",
            Icon::Download => "download",
            Icon::List => "list",
            Icon::X => "x",
            Icon::Minus => "minus",
            Icon::Square => "square",
            Icon::Copy => "copy",
            Icon::UserPlus => "user-plus",
            Icon::BookUser => "book-user",
            Icon::Upload => "upload",
            Icon::CircleHelp => "circle-help",
            Icon::Info => "info",
            Icon::Globe => "globe",
            Icon::Bug => "bug",
            Icon::Bell => "bell",
            Icon::Keyboard => "keyboard",
            Icon::SlidersHorizontal => "sliders-horizontal",
            Icon::HardDrive => "hard-drive",
            Icon::ShieldX => "shield-x",
            Icon::LockOpen => "lock-open",
            Icon::Key => "key",
            Icon::Image => "image",
            Icon::Link => "link",
        }
    }

    pub fn from_name(name: &str) -> Option<Icon> {
        Icon::ALL.into_iter().find(|i| i.name() == name)
    }

    /// Iced-Handle, einmal pro Icon erzeugt, damit der Renderer-Cache greift.
    pub fn handle(self) -> svg::Handle {
        static HANDLES: OnceLock<Vec<svg::Handle>> = OnceLock::new();
        let handles = HANDLES.get_or_init(|| {
            Icon::ALL
                .iter()
                .map(|icon| svg::Handle::from_memory(icon.bytes()))
                .collect()
        });
        let index = Icon::ALL.iter().position(|i| *i == self).unwrap_or(0);
        handles[index].clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for icon in Icon::ALL {
            assert_eq!(Icon::from_name(icon.name()), Some(icon));
        }
        assert_eq!(Icon::Trash2.name(), "trash-2");
        assert_eq!(Icon::from_name("gibt-es-nicht"), None);
    }

    #[test]
    fn all_icons_are_svg_with_design_stroke() {
        for icon in Icon::ALL {
            let text = std::str::from_utf8(icon.bytes()).unwrap();
            assert!(text.contains("<svg"), "{icon:?}");
            assert!(text.contains("stroke-width=\"2.33\""), "{icon:?}");
            assert!(text.contains("currentColor"), "{icon:?}");
        }
    }
}
