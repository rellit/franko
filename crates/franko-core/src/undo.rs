//! Rückgängig-Stapel (M08): Jede Aktion legt einen Schritt mit ihren Umkehrungen ab; Strg+Z bzw.
//! „Rückgängig“ in der Hinweisleiste nimmt den obersten. Die Umkehrungen selbst kennt die
//! Oberfläche (Mail zurück in ihren Ordner, Flags zurück).

/// Ein Schritt: Text der Hinweisleiste und die Umkehrungen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step<T> {
    /// Laufende Nummer (die Hinweisleiste merkt sich, welchen Schritt sie zeigt).
    pub id: u64,
    pub text: String,
    pub items: Vec<T>,
}

#[derive(Debug, Clone)]
pub struct UndoStack<T> {
    steps: Vec<Step<T>>,
    next: u64,
    limit: usize,
}

impl<T> Default for UndoStack<T> {
    fn default() -> Self {
        Self::new(50)
    }
}

impl<T> UndoStack<T> {
    pub fn new(limit: usize) -> Self {
        Self {
            steps: Vec::new(),
            next: 1,
            limit: limit.max(1),
        }
    }

    /// Legt einen Schritt ab und gibt seine Nummer zurück. Ohne Umkehrungen wird nichts abgelegt.
    pub fn push(&mut self, text: impl Into<String>, items: Vec<T>) -> Option<u64> {
        if items.is_empty() {
            return None;
        }
        let id = self.next;
        self.next += 1;
        self.steps.push(Step {
            id,
            text: text.into(),
            items,
        });
        if self.steps.len() > self.limit {
            self.steps.remove(0);
        }
        Some(id)
    }

    /// Nimmt den obersten Schritt.
    pub fn pop(&mut self) -> Option<Step<T>> {
        self.steps.pop()
    }

    /// Nimmt einen bestimmten Schritt (Knopf in einer älteren Hinweisleiste).
    pub fn take(&mut self, id: u64) -> Option<Step<T>> {
        let i = self.steps.iter().position(|s| s.id == id)?;
        Some(self.steps.remove(i))
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Schritte entfernen, deren Umkehrungen nicht mehr gelten (z. B. Konto entfernt).
    pub fn retain_items(&mut self, keep: impl Fn(&T) -> bool) {
        for s in &mut self.steps {
            s.items.retain(&keep);
        }
        self.steps.retain(|s| !s.items.is_empty());
    }
}

/// Text der Hinweisleiste: „3 Nachrichten nach Archiv verschoben“.
pub fn message_count(n: usize) -> String {
    use crate::i18n::{number, tr, trf};
    if n == 1 {
        tr("1 Nachricht").to_owned()
    } else {
        trf("{n} Nachrichten", &[("n", &number(n as u64))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_in_first_out_with_limit() {
        let mut s = UndoStack::new(2);
        assert_eq!(s.push("leer", Vec::<u8>::new()), None);
        let a = s.push("a", vec![1]).unwrap_or_default();
        let b = s.push("b", vec![2]).unwrap_or_default();
        let c = s.push("c", vec![3]).unwrap_or_default();
        assert!(a < b && b < c);
        assert_eq!(s.len(), 2, "ältester fällt heraus");
        assert_eq!(s.take(a), None);
        assert_eq!(s.take(b).map(|x| x.items), Some(vec![2]));
        assert_eq!(s.pop().map(|x| x.text), Some("c".to_owned()));
        assert!(s.pop().is_none() && s.is_empty());
    }

    #[test]
    fn retain_drops_empty_steps() {
        let mut s = UndoStack::default();
        s.push("a", vec![1, 2]);
        s.push("b", vec![3]);
        s.retain_items(|x| *x != 3 && *x != 1);
        assert_eq!(s.len(), 1);
        assert_eq!(s.pop().map(|x| x.items), Some(vec![2]));
    }

    #[test]
    fn counts_read_naturally() {
        assert_eq!(message_count(1), "1 Nachricht");
        assert_eq!(message_count(3), "3 Nachrichten");
    }
}
