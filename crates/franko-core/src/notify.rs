//! Benachrichtigungen über neue Mails (M14): wofür eine Meldung erscheint.
//!
//! Je Posteingang merkt sich Franko die höchste bekannte UID (Wasserlinie). Der erste Abgleich nach
//! dem Start setzt sie nur – sonst käme nach jedem Start eine Flut alter Mails. Danach melden sich
//! ungelesene Mails mit einer UID über der Wasserlinie, sofern das Konto Benachrichtigungen zeigt.
//! Sinkt die höchste UID (neue UIDVALIDITY, Cache geleert), gilt der Ordner als neu.

use std::collections::HashMap;
use std::hash::Hash;

/// Bis zu so vielen neuen Mails je Abgleich kommt je Mail eine Meldung, darüber eine Sammelmeldung.
pub const SINGLE_MAX: usize = 3;

/// Eine Meldung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notice<T> {
    /// Eine Mail (Absender, Betreff); Klick öffnet sie.
    Single(T),
    /// Mehrere Mails auf einmal.
    Many(Vec<T>),
}

/// Wasserlinien je Ordner.
#[derive(Debug, Clone)]
pub struct Watermarks<K> {
    marks: HashMap<K, u32>,
}

impl<K> Default for Watermarks<K> {
    fn default() -> Self {
        Self {
            marks: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> Watermarks<K> {
    /// UID, über der Mails als neu zählen; `None`: Ordner noch nie abgeglichen.
    pub fn after(&self, key: &K) -> Option<u32> {
        self.marks.get(key).copied()
    }

    /// Nach einem Abgleich: `max_uid` ist die höchste UID im Ordner, `fresh` die ungelesenen Mails
    /// über [`Self::after`] mit ihrer UID. `enabled`: Das Konto zeigt Benachrichtigungen.
    pub fn update<T>(
        &mut self,
        key: K,
        max_uid: Option<u32>,
        fresh: Vec<(u32, T)>,
        enabled: bool,
    ) -> Vec<Notice<T>> {
        let top = max_uid.unwrap_or(0);
        let Some(previous) = self.marks.get(&key).copied() else {
            self.marks.insert(key, top);
            return Vec::new();
        };
        if top < previous {
            self.marks.insert(key, top);
            return Vec::new();
        }
        self.marks.insert(key, top);
        if !enabled {
            return Vec::new();
        }
        let fresh: Vec<T> = fresh
            .into_iter()
            .filter(|(uid, _)| *uid > previous && *uid <= top)
            .map(|(_, t)| t)
            .collect();
        if fresh.len() > SINGLE_MAX {
            vec![Notice::Many(fresh)]
        } else {
            fresh.into_iter().map(Notice::Single).collect()
        }
    }

    /// Ordner vergessen (Konto entfernt, Cache geleert): Der nächste Abgleich setzt neu an.
    pub fn forget(&mut self, key: &K) {
        self.marks.remove(key);
    }

    /// Alle Ordner vergessen, für die `drop` zutrifft.
    pub fn forget_where(&mut self, mut drop: impl FnMut(&K) -> bool) {
        self.marks.retain(|k, _| !drop(k));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mails(uids: &[u32]) -> Vec<(u32, u32)> {
        uids.iter().map(|u| (*u, *u)).collect()
    }

    #[test]
    fn first_sync_only_sets_the_watermark() {
        let mut w = Watermarks::default();
        assert_eq!(w.after(&1), None);
        assert!(w.update(1, Some(40), mails(&[38, 39, 40]), true).is_empty());
        assert_eq!(w.after(&1), Some(40));
    }

    #[test]
    fn new_unread_mails_are_announced_once() {
        let mut w = Watermarks::default();
        w.update(1, Some(40), mails(&[]), true);
        assert_eq!(
            w.update(1, Some(42), mails(&[41, 42]), true),
            [Notice::Single(41), Notice::Single(42)]
        );
        assert_eq!(w.after(&1), Some(42));
        // Derselbe Stand noch einmal: nichts Neues.
        assert!(w.update(1, Some(42), mails(&[41, 42]), true).is_empty());
    }

    #[test]
    fn switched_off_accounts_stay_silent_but_move_on() {
        let mut w = Watermarks::default();
        w.update(1, Some(10), mails(&[]), false);
        assert!(w.update(1, Some(12), mails(&[11, 12]), false).is_empty());
        // Wieder eingeschaltet: Was beim Ausschalten kam, meldet sich nicht nachträglich.
        assert_eq!(
            w.update(1, Some(13), mails(&[11, 12, 13]), true),
            [Notice::Single(13)]
        );
    }

    #[test]
    fn many_mails_make_one_notice() {
        let mut w = Watermarks::default();
        w.update(1, Some(0), mails(&[]), true);
        assert_eq!(
            w.update(1, Some(5), mails(&[1, 2, 3, 4, 5]), true),
            [Notice::Many(vec![1, 2, 3, 4, 5])]
        );
    }

    #[test]
    fn a_lower_top_uid_starts_over() {
        let mut w = Watermarks::default();
        w.update(1, Some(500), mails(&[]), true);
        // Neue UIDVALIDITY: alles neu nummeriert, keine Flut.
        assert!(w.update(1, Some(20), mails(&[19, 20]), true).is_empty());
        assert_eq!(w.after(&1), Some(20));
        assert_eq!(
            w.update(1, Some(21), mails(&[21]), true),
            [Notice::Single(21)]
        );
    }

    #[test]
    fn folders_are_independent_and_can_be_forgotten() {
        let mut w = Watermarks::default();
        w.update(1, Some(5), mails(&[]), true);
        w.update(2, Some(7), mails(&[]), true);
        w.forget(&1);
        assert_eq!(w.after(&1), None);
        assert_eq!(w.after(&2), Some(7));
        w.forget_where(|k| *k == 2);
        assert_eq!(w.after(&2), None);
    }
}
