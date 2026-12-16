//! Drag & Drop innerhalb der App (ADR 0006), reine Logik: gedrückt → ziehen (ab 4 px) → über
//! einem Ziel → loslassen. Ein Loslassen ohne Ziehen ist ein Klick; Escape bricht ab.

use crate::reader::Source;

/// Ab dieser Bewegung (px) wird aus einem Druck ein Ziehen.
pub const THRESHOLD: f32 = 4.0;

/// Was gezogen wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Dragged {
    /// Zeile der Liste, auf der gedrückt wurde (gezogen wird die Auswahl, wenn sie dazugehört).
    Row(i64),
    /// Ordner aus dem Baum (umhängen).
    Folder(franko_store::FolderId),
}

/// Ergebnis des Loslassens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Release {
    /// Nicht gezogen: ein gewöhnlicher Klick.
    Click(Dragged),
    /// Über einem Ziel losgelassen.
    Drop(Dragged, Source),
    /// Gezogen, aber nirgends abgelegt (oder nichts gedrückt).
    Nothing,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Drag {
    pressed: Option<Dragged>,
    origin: Option<(f32, f32)>,
    /// Zeigerposition im Fenster (für das Drag-Abbild).
    pub position: Option<(f32, f32)>,
    /// Ziehen hat begonnen (Schwelle überschritten).
    pub active: bool,
    /// Ziel unter dem Zeiger.
    pub over: Option<Source>,
}

impl Drag {
    pub fn press(&mut self, what: Dragged) {
        *self = Drag {
            pressed: Some(what),
            over: self.over,
            ..Drag::default()
        };
    }

    pub fn pressed(&self) -> Option<&Dragged> {
        self.pressed.as_ref()
    }

    /// Zeiger bewegt; `true`, wenn damit das Ziehen beginnt.
    pub fn moved(&mut self, x: f32, y: f32) -> bool {
        self.position = Some((x, y));
        if self.pressed.is_none() || self.active {
            return false;
        }
        match self.origin {
            None => {
                self.origin = Some((x, y));
                false
            }
            Some((ox, oy)) => {
                if (x - ox).hypot(y - oy) >= THRESHOLD {
                    self.active = true;
                }
                self.active
            }
        }
    }

    /// Zeiger über einem Ziel (auch ohne Ziehen, für die Hervorhebung beim Ziehen).
    pub fn enter(&mut self, target: Source) {
        self.over = Some(target);
    }

    pub fn exit(&mut self, target: Source) {
        if self.over == Some(target) {
            self.over = None;
        }
    }

    pub fn release(&mut self) -> Release {
        let over = self.over;
        let pressed = self.pressed.take();
        let active = self.active;
        *self = Drag {
            over,
            ..Drag::default()
        };
        match (pressed, active, over) {
            (Some(what), false, _) => Release::Click(what),
            (Some(what), true, Some(target)) => Release::Drop(what, target),
            _ => Release::Nothing,
        }
    }

    pub fn cancel(&mut self) {
        *self = Drag {
            over: self.over,
            ..Drag::default()
        };
    }

    /// Ziel hervorheben?
    pub fn highlights(&self, target: Source) -> bool {
        self.active && self.over == Some(target)
    }
}

#[cfg(test)]
mod tests {
    use franko_store::FolderId;

    use super::*;
    use crate::folders::Role;

    #[test]
    fn click_stays_a_click_below_the_threshold() {
        let mut d = Drag::default();
        d.press(Dragged::Row(7));
        assert!(!d.moved(10.0, 10.0));
        assert!(!d.moved(12.0, 12.0), "weniger als 4 px");
        assert_eq!(d.release(), Release::Click(Dragged::Row(7)));
        assert_eq!(d.pressed(), None);
    }

    #[test]
    fn drop_on_the_target_under_the_pointer() {
        let mut d = Drag::default();
        let archive = Source::Shared(Role::Archive);
        d.press(Dragged::Row(7));
        d.moved(10.0, 10.0);
        assert!(d.moved(10.0, 20.0));
        assert!(!d.highlights(archive));
        d.enter(archive);
        assert!(d.highlights(archive));
        d.exit(Source::Folder(FolderId(3)));
        assert!(d.highlights(archive), "fremdes Verlassen ändert nichts");
        assert_eq!(d.release(), Release::Drop(Dragged::Row(7), archive));
    }

    #[test]
    fn nowhere_or_escape_drops_nothing() {
        let mut d = Drag::default();
        d.press(Dragged::Folder(FolderId(2)));
        d.moved(0.0, 0.0);
        d.moved(0.0, 50.0);
        assert_eq!(d.release(), Release::Nothing);
        d.press(Dragged::Row(1));
        d.moved(0.0, 0.0);
        d.moved(0.0, 50.0);
        d.enter(Source::Shared(Role::Inbox));
        d.cancel();
        assert!(!d.active);
        assert_eq!(d.release(), Release::Nothing);
    }
}
