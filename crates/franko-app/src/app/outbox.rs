//! Postausgang (M10): verschickt fällige Mails je Konto über SMTP, wiederholt nach
//! vorübergehenden Fehlern mit wachsendem Abstand, sofort nach einer Wiederverbindung.
//!
//! Jede Mail geht höchstens einmal hinaus: [`Store::outbox_claim`] markiert sie atomar, und
//! ein Abbruch nach dem abschließenden Punkt gilt als dauerhaft (der Nutzer prüft und sendet
//! von Hand erneut).

use std::sync::Arc;
use std::time::Duration;

use franko_core::account::{AccountId, Protocol};
use franko_core::i18n::{number, tr, trf};
use franko_store::{DraftFile, OutboxSummary, Store};
use iced::Task;

use super::{Franko, Message, unix_now};
use crate::compose::Draft;
use crate::sync as engines;

/// Abstand bis zum nächsten Versuch nach `attempts` Fehlversuchen.
pub fn backoff(attempts: i64) -> i64 {
    match attempts {
        ..=1 => 30,
        2 => 60,
        3 => 120,
        4 => 300,
        _ => 600,
    }
}

/// Nachrichten des Postausgangs.
#[derive(Debug, Clone)]
pub enum OutboxMsg {
    /// Fällige Mails verschicken (alle Konten).
    Kick,
    /// Ein Konto ist fertig; `sent`/`failed` Anzahl.
    Finished(AccountId, Result<Report, String>),
    Loaded(Result<Vec<OutboxSummary>, String>),
    /// Postausgang in der Liste zeigen.
    Show,
    SendNow(i64),
    /// Zurück ins Verfassen-Fenster (Bearbeiten, „Rückgängig“ beim verzögerten Senden).
    Edit(i64),
    Delete(i64),
    Taken(Result<Option<Box<Taken>>, String>, bool),
    /// Zeitpunkt des nächsten geplanten Versuchs erreicht.
    Wake(i64),
}

/// Aus dem Postausgang genommen: Entwurf und Dateien.
pub type Taken = (Draft, Vec<DraftFile>);

/// Ergebnis eines Durchgangs für ein Konto.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub sent: usize,
    pub failed: usize,
    /// Dauerhafte Fehler (Meldung des Servers).
    pub permanent: Vec<String>,
}

impl Franko {
    pub(super) fn outbox_update(&mut self, msg: OutboxMsg) -> Task<Message> {
        match msg {
            OutboxMsg::Kick => self.outbox_kick(),
            OutboxMsg::Finished(account, result) => {
                self.outbox_busy.remove(&account);
                let mut tasks = vec![self.load_outbox()];
                match result {
                    Ok(report) => {
                        if report.sent > 0 {
                            // Kopie nach Gesendet und Markierungen am Original.
                            tasks.push(self.update(Message::QueueChanged(account.clone())));
                        }
                        if let Some(error) = report.permanent.first() {
                            tasks.push(self.show_toast(
                                trf(
                                    "Nicht gesendet: {error} – die Mail wartet im Postausgang.",
                                    &[("error", error)],
                                ),
                                None,
                            ));
                        } else if report.sent > 0 && self.settings.writing.send_delay == 0 {
                            let text = if report.sent == 1 {
                                tr("Mail gesendet").to_owned()
                            } else {
                                trf("{n} Mails gesendet", &[("n", &number(report.sent as u64))])
                            };
                            tasks.push(self.show_toast(text, None));
                        }
                    }
                    Err(e) => tracing::error!(error = %e, "Postausgang nicht bearbeitet"),
                }
                Task::batch(tasks)
            }
            OutboxMsg::Loaded(Ok(list)) => {
                let now = unix_now();
                // Nächster Versuch: frühester Zeitpunkt einer wartenden Mail.
                let next = list
                    .iter()
                    .filter(|m| !m.permanent && !m.sending)
                    .map(|m| m.not_before)
                    .min();
                self.outbox = list;
                if self.outbox.is_empty() && self.show_outbox {
                    self.show_outbox = false;
                }
                match next {
                    Some(at) if self.outbox_wake.is_none_or(|w| at < w || w <= now) => {
                        self.outbox_wake = Some(at);
                        let wait = Duration::from_secs((at - now).max(0) as u64);
                        Task::perform(async move { tokio::time::sleep(wait).await }, move |()| {
                            Message::Outbox(OutboxMsg::Wake(at))
                        })
                    }
                    _ => Task::none(),
                }
            }
            OutboxMsg::Loaded(Err(e)) => {
                tracing::error!(error = %e, "Postausgang nicht gelesen");
                Task::none()
            }
            OutboxMsg::Wake(at) => {
                if self.outbox_wake == Some(at) {
                    self.outbox_wake = None;
                }
                self.outbox_kick()
            }
            OutboxMsg::Show => {
                self.show_outbox = true;
                self.load_outbox()
            }
            OutboxMsg::SendNow(id) => {
                let Some(store) = self.store.clone() else {
                    return Task::none();
                };
                Task::perform(
                    engines::blocking(move || {
                        store
                            .outbox_retry(id, unix_now())
                            .map_err(|e| e.to_string())
                    }),
                    |r| match r {
                        Ok(()) => Message::Outbox(OutboxMsg::Kick),
                        Err(e) => Message::Outbox(OutboxMsg::Loaded(Err(e))),
                    },
                )
            }
            OutboxMsg::Edit(id) => self.outbox_take(id, true),
            OutboxMsg::Delete(id) => {
                let subject = self
                    .outbox
                    .iter()
                    .find(|m| m.id == id)
                    .map(|m| m.subject.clone())
                    .unwrap_or_default();
                self.confirm_outbox_delete(id, &subject)
            }
            OutboxMsg::Taken(Ok(Some(taken)), edit) => {
                let (draft, files) = *taken;
                if self.toast.as_ref().is_some_and(|t| t.outbox.is_some()) {
                    self.toast = None;
                }
                let reload = self.load_outbox();
                if edit {
                    Task::batch([reload, self.open_composer(draft, files, None)])
                } else {
                    reload
                }
            }
            OutboxMsg::Taken(Ok(None), _) => Task::batch([
                self.load_outbox(),
                self.show_toast(
                    tr("Zu spät – die Mail ist schon unterwegs.").to_owned(),
                    None,
                ),
            ]),
            OutboxMsg::Taken(Err(e), _) => {
                tracing::error!(error = %e, "Mail nicht aus dem Postausgang genommen");
                self.show_toast(trf("Nicht möglich: {error}", &[("error", &e)]), None)
            }
        }
    }

    /// Liest den Postausgang neu (Ordnerleiste, Liste).
    pub(super) fn load_outbox(&self) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        Task::perform(
            engines::blocking(move || store.outbox_list().map_err(|e| e.to_string())),
            |r| Message::Outbox(OutboxMsg::Loaded(r)),
        )
    }

    /// Verschickt fällige Mails: ein Durchgang je Konto, nie zwei gleichzeitig.
    pub(super) fn outbox_kick(&mut self) -> Task<Message> {
        let (Some(store), Some(secrets)) = (self.store.clone(), self.secrets.clone()) else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        for account in &self.settings.accounts {
            if account.smtp.host.trim().is_empty() || self.outbox_busy.contains(&account.id) {
                continue;
            }
            self.outbox_busy.insert(account.id.clone());
            let id = account.id.clone();
            let (store, secrets) = (store.clone(), secrets.clone());
            tasks.push(Task::perform(
                send_due(store, secrets, account.clone()),
                move |r| Message::Outbox(OutboxMsg::Finished(id.clone(), r)),
            ));
        }
        Task::batch(tasks)
    }

    /// Sendet, was fällig ist, und versucht nach einem vorübergehenden Fehler Wartendes sofort
    /// erneut. Geplante Mails und endgültig abgelehnte bleiben liegen.
    pub(super) fn outbox_send_waiting(&mut self) -> Task<Message> {
        let waiting: Vec<i64> = self
            .outbox
            .iter()
            .filter(|m| m.attempts > 0 && !m.permanent && !m.sending)
            .map(|m| m.id)
            .collect();
        match self.store.clone() {
            Some(store) if !waiting.is_empty() => Task::perform(
                engines::blocking(move || {
                    waiting
                        .into_iter()
                        .try_for_each(|id| store.outbox_retry(id, unix_now()))
                        .map_err(|e| e.to_string())
                }),
                |r| match r {
                    Ok(()) => Message::Outbox(OutboxMsg::Kick),
                    Err(e) => Message::Outbox(OutboxMsg::Loaded(Err(e))),
                },
            ),
            _ => self.outbox_kick(),
        }
    }

    /// Nach der Rückfrage: Mail samt Entwurf löschen.
    pub(super) fn outbox_delete(&mut self, id: i64) -> Task<Message> {
        self.outbox_take(id, false)
    }

    /// Mail aus dem Postausgang nehmen; mit `edit` zurück ins Verfassen-Fenster, sonst samt
    /// Entwurf löschen.
    fn outbox_take(&mut self, id: i64, edit: bool) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        let (writes, ticket) = (self.draft_writes.clone(), self.draft_writes.ticket());
        let opener = self.opener();
        Task::perform(
            engines::blocking(move || {
                let Some(draft) = store.outbox_take(id).map_err(|e| e.to_string())? else {
                    return Ok(None);
                };
                let Some(key) = draft else {
                    return Ok(Some(Box::new((Draft::default(), Vec::new()))));
                };
                if !edit {
                    writes.run(&key, ticket, || {
                        store.draft_delete(&key).map_err(|e| e.to_string())
                    })?;
                    return Ok(Some(Box::new((Draft::default(), Vec::new()))));
                }
                let json = store.draft(&key).map_err(|e| e.to_string())?;
                let mut draft: Draft = match json {
                    Some(j) => crate::compose::parse_draft(&j, opener.as_ref()).or_else(|e| {
                        if j.contains("\"sealed\"") {
                            Err(e)
                        } else {
                            Ok(Draft::default())
                        }
                    })?,
                    None => Draft::default(),
                };
                draft.id = key.clone();
                let files = super::compose_crypto::draft_files(&store, &key, opener.as_ref())?;
                Ok(Some(Box::new((draft, files))))
            }),
            move |r| Message::Outbox(OutboxMsg::Taken(r, edit)),
        )
    }

    /// Verbindung eines Kontos wieder da: wartende Mails sofort versuchen.
    pub(super) fn outbox_online(&mut self, account: AccountId) -> Task<Message> {
        let Some(store) = self.store.clone() else {
            return Task::none();
        };
        Task::perform(
            engines::blocking(move || {
                store
                    .outbox_wake(&account, unix_now())
                    .map_err(|e| e.to_string())
            }),
            |r| match r {
                Ok(0) => Message::Noop,
                Ok(_) => Message::Outbox(OutboxMsg::Kick),
                Err(e) => Message::Outbox(OutboxMsg::Loaded(Err(e))),
            },
        )
    }

    /// Hinweis „Mail wird gesendet – Rückgängig“ für die Dauer der Verzögerung.
    pub(super) fn show_send_toast(&mut self, id: i64, delay: u32) -> Task<Message> {
        self.toast_serial += 1;
        let serial = self.toast_serial;
        self.toast = Some(super::Toast {
            serial,
            text: tr("Mail wird gesendet").to_owned(),
            undo: None,
            outbox: Some(id),
        });
        Task::perform(
            async move { tokio::time::sleep(Duration::from_secs(u64::from(delay))).await },
            move |()| Message::Action(super::ActionMsg::ToastExpired(serial)),
        )
    }
}

/// Ein Durchgang für ein Konto: fällige Mails nehmen, verschicken, Ergebnis sofort je Mail
/// festhalten (ein Absturz dazwischen lässt die Mail „wird gesendet“ stehen; beim nächsten
/// Start wartet sie dann auf den Nutzer).
async fn send_due(
    store: Arc<Store>,
    secrets: Arc<dyn franko_secrets::SecretStore>,
    settings: franko_core::account::Account,
) -> Result<Report, String> {
    let account = settings.id.clone();
    let claim = {
        let (store, account) = (store.clone(), account.clone());
        engines::blocking(move || {
            store
                .outbox_claim(&account, unix_now())
                .map_err(|e| e.to_string())
        })
        .await?
    };
    let mut report = Report::default();
    if claim.is_empty() {
        return Ok(report);
    }
    let mut access = crate::access::load(secrets, settings.clone(), Protocol::Smtp).await;
    for item in claim {
        let result = match &access {
            Ok(a) => {
                let cfg = crate::access::smtp_config(&settings.smtp, a);
                let mut r =
                    franko_smtp::submit(&cfg, &a.secret, &item.sender, &item.recipients, &item.raw)
                        .await;
                // OAuth2: Ein abgelehntes Token einmal erzwungen erneuern und neu versuchen.
                if let (Err(franko_smtp::SmtpError::AuthRejected(_)), Some(tokens)) =
                    (&r, a.tokens.clone())
                {
                    use franko_core::credentials::TokenSource as _;
                    if let Ok(fresh) = tokens.access_token(true).await {
                        let retry = crate::access::Access {
                            secret: fresh,
                            ..a.clone()
                        };
                        r = franko_smtp::submit(
                            &cfg,
                            &retry.secret,
                            &item.sender,
                            &item.recipients,
                            &item.raw,
                        )
                        .await;
                        access = Ok(retry);
                    }
                }
                r.map_err(|e| (e.to_string(), e.is_permanent()))
            }
            Err(crate::access::Missing::Password) => Err((
                tr("Für den Postausgang ist kein Passwort gespeichert.").to_owned(),
                true,
            )),
            Err(crate::access::Missing::Authorization(e)) => Err((e.clone(), true)),
            Err(crate::access::Missing::Failed(e)) => {
                Err((trf("Schlüsselbund: {error}", &[("error", e)]), false))
            }
        };
        let store = store.clone();
        let id = item.id;
        let attempts = item.attempts + 1;
        match result {
            Ok(()) => {
                engines::blocking(move || {
                    store.outbox_sent(id, unix_now()).map_err(|e| e.to_string())
                })
                .await?;
                report.sent += 1;
            }
            Err((error, permanent)) => {
                tracing::warn!(permanent, attempts, "Versand fehlgeschlagen");
                let retry = unix_now() + backoff(attempts);
                let text = error.clone();
                engines::blocking(move || {
                    store
                        .outbox_failed(id, &text, permanent, retry)
                        .map_err(|e| e.to_string())
                })
                .await?;
                report.failed += 1;
                if permanent {
                    report.permanent.push(error);
                }
            }
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::backoff;

    #[test]
    fn retries_slow_down_to_ten_minutes() {
        let steps: Vec<i64> = (1..=7).map(backoff).collect();
        assert_eq!(steps, [30, 60, 120, 300, 600, 600, 600]);
    }
}
