//! M10: Ein lokal gesicherter Entwurf übersteht den Absturz der App. Der Test startet sich selbst
//! als Kindprozess, der einen Entwurf sichert und sich dann hart beendet (`abort`, ohne
//! Aufräumen); danach öffnet er den Cache neu.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::process::Command;

use franko_store::{DraftFile, Store};

const CHILD: &str = "FRANKO_DRAFT_CRASH_DIR";

#[test]
fn draft_survives_a_crash() {
    if let Ok(dir) = std::env::var(CHILD) {
        let store = Store::open(&PathBuf::from(dir)).unwrap();
        store
            .draft_save("d1", "{\"subject\":\"Nach dem Absturz\"}", 1)
            .unwrap();
        store
            .draft_file_put(
                "d1",
                &DraftFile {
                    file: 1,
                    name: "Übersicht.pdf".into(),
                    mime: "application/pdf".into(),
                    data: b"%PDF".to_vec(),
                },
                1,
            )
            .unwrap();
        // Kein Drop, kein Checkpoint: wie ein Absturz.
        std::process::abort();
    }
    let dir = std::env::temp_dir().join(format!("franko-draft-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let status = Command::new(std::env::current_exe().unwrap())
        .args(["draft_survives_a_crash", "--exact", "--nocapture"])
        .env(CHILD, &dir)
        .status()
        .unwrap();
    assert!(!status.success(), "Kindprozess sollte abstürzen");
    let store = Store::open(&dir).unwrap();
    assert_eq!(
        store.open_drafts().unwrap(),
        [(
            "d1".to_owned(),
            "{\"subject\":\"Nach dem Absturz\"}".to_owned()
        )]
    );
    assert_eq!(store.draft_files("d1").unwrap()[0].name, "Übersicht.pdf");
    drop(store);
    std::fs::remove_dir_all(&dir).unwrap();
}
