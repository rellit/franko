//! Tab und Umschalt+Tab wechseln zwischen den Eingabefeldern eines Fensters. Iced tut das nicht
//! von selbst; seine Fokus-Operationen laufen außerdem über alle Fenster. Deshalb trägt der
//! äußerste Container jedes Fensters eine eigene Id, und der Wechsel bleibt darin.

use iced::advanced::widget::operation::focusable::{Count, Focusable, count};
use iced::advanced::widget::operation::{self, Operation};
use iced::advanced::widget::{Id, operate};
use iced::{Element, Rectangle, Task, window};

/// Id des äußersten Containers eines Fensters.
pub fn root_id(window: window::Id) -> Id {
    Id::from(format!("fenster-{window:?}"))
}

/// Legt den äußersten Container mit der Id des Fensters um dessen Inhalt.
pub fn root<'a, Message: 'a>(
    window: window::Id,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    iced::widget::container(content).id(root_id(window)).into()
}

/// Fokus auf das nächste (bzw. vorige) Eingabefeld des Fensters; nach dem letzten kommt wieder
/// das erste.
pub fn cycle<T: Send + 'static>(window: window::Id, forward: bool) -> Task<T> {
    let step = if forward {
        operation::then(count(), |count| Cycle::new(count, true))
    } else {
        operation::then(count(), |count| Cycle::new(count, false))
    };
    operate(operation::scope(root_id(window), step))
}

/// Gibt dem Feld nach dem fokussierten den Fokus (ringsum).
pub struct Cycle {
    count: Count,
    current: usize,
    forward: bool,
}

impl Cycle {
    pub fn new(count: Count, forward: bool) -> Self {
        Self {
            count,
            current: 0,
            forward,
        }
    }

    /// Index des Felds, das den Fokus bekommt.
    pub fn target(&self) -> Option<usize> {
        let total = self.count.total;
        if total == 0 {
            return None;
        }
        Some(match (self.count.focused, self.forward) {
            (None, true) => 0,
            (None, false) => total - 1,
            (Some(f), true) => (f + 1) % total,
            (Some(f), false) => (f + total - 1) % total,
        })
    }
}

impl<T> Operation<T> for Cycle {
    fn focusable(&mut self, _id: Option<&Id>, _bounds: Rectangle, state: &mut dyn Focusable) {
        let target = self.target();
        if Some(self.current) == target {
            state.focus();
        } else if Some(self.current) == self.count.focused {
            state.unfocus();
        }
        self.current += 1;
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Field(bool);

    impl Focusable for Field {
        fn is_focused(&self) -> bool {
            self.0
        }
        fn focus(&mut self) {
            self.0 = true;
        }
        fn unfocus(&mut self) {
            self.0 = false;
        }
    }

    /// Wendet einen Schritt auf drei Felder an und gibt den Index des fokussierten zurück.
    fn step(focused: Option<usize>, forward: bool) -> Vec<bool> {
        let mut fields: Vec<Field> = (0..3).map(|i| Field(Some(i) == focused)).collect();
        let mut op = Cycle::new(Count { focused, total: 3 }, forward);
        for f in &mut fields {
            Operation::<()>::focusable(&mut op, None, Rectangle::default(), f);
        }
        fields.iter().map(|f| f.0).collect()
    }

    #[test]
    fn tab_moves_to_the_next_field_and_wraps() {
        assert_eq!(step(None, true), [true, false, false]);
        assert_eq!(step(Some(0), true), [false, true, false]);
        assert_eq!(step(Some(2), true), [true, false, false], "ringsum");
    }

    #[test]
    fn shift_tab_moves_back_and_wraps() {
        assert_eq!(step(None, false), [false, false, true]);
        assert_eq!(step(Some(1), false), [true, false, false]);
        assert_eq!(step(Some(0), false), [false, false, true], "ringsum");
    }

    #[test]
    fn no_fields_no_focus() {
        let op = Cycle::new(Count::default(), true);
        assert_eq!(op.target(), None);
    }
}
