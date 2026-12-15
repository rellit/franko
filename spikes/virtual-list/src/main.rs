//! Spike M01: 100.000 Listenzeilen in Iced 0.14 flüssig scrollen.
//!
//! Wegwerf-Code. `MODE=virtual` (Standard) baut nur die sichtbaren Zeilen plus Abstandshalter,
//! `MODE=naive` legt alle Zeilen in eine `column`. Das Programm scrollt selbst (gleichmäßig, dann
//! Sprünge), misst Bildabstände und `view()`-Zeiten und beendet sich nach `SECONDS` Sekunden.
//!
//!     cargo run --release -p spike-virtual-list
//!     MODE=naive ROWS=100000 cargo run --release -p spike-virtual-list

use std::cell::RefCell;
use std::time::{Duration, Instant};

use iced::widget::{column, container, operation, row, scrollable, space, text};
use iced::{Element, Length, Subscription, Task, window};

const ROW_H: f32 = 62.0; // tokens.json: sizes.listRowTwoLine
const SCROLL_ID: &str = "liste";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Virtual,
    Naive,
}

struct Mail {
    sender: String,
    subject: String,
    date: String,
}

struct App {
    mode: Mode,
    mails: Vec<Mail>,
    offset: f32,
    viewport_h: f32,
    started: Instant,
    last_frame: Option<Instant>,
    frame_gaps: Vec<Duration>,
    jump_gaps: Vec<Duration>,
    pending_jump: Option<Instant>,
    view_times: RefCell<Vec<Duration>>,
    seconds: u64,
    phase: u32,
}

#[derive(Debug, Clone)]
enum Msg {
    Scrolled(scrollable::Viewport),
    Frame(Instant),
}

fn env_or<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn rss_mib() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map(|kib| kib / 1024.0)
        .unwrap_or(0.0)
}

impl App {
    fn new() -> (Self, Task<Msg>) {
        let mode = match std::env::var("MODE").as_deref() {
            Ok("naive") => Mode::Naive,
            _ => Mode::Virtual,
        };
        let rows: usize = env_or("ROWS", 100_000);
        let mails = (0..rows)
            .map(|i| Mail {
                sender: format!("Absender Nummer {}", i % 977),
                subject: format!(
                    "Betreff {i}: Rechnung, Newsletter oder Rückfrage zum Projekt {}",
                    i % 31
                ),
                date: format!("{:02}.{:02}.2026", i % 28 + 1, i % 12 + 1),
            })
            .collect();
        (
            App {
                mode,
                mails,
                offset: 0.0,
                viewport_h: 800.0,
                started: Instant::now(),
                last_frame: None,
                frame_gaps: Vec::new(),
                jump_gaps: Vec::new(),
                pending_jump: None,
                view_times: RefCell::new(Vec::new()),
                seconds: env_or("SECONDS", 6),
                phase: 0,
            },
            Task::none(),
        )
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Scrolled(v) => {
                self.offset = v.absolute_offset().y;
                self.viewport_h = v.bounds().height;
                Task::none()
            }
            Msg::Frame(now) => {
                if let Some(at) = self.pending_jump.take() {
                    self.jump_gaps.push(now.saturating_duration_since(at));
                } else if let Some(last) = self.last_frame {
                    self.frame_gaps.push(now - last);
                }
                self.last_frame = Some(now);
                let elapsed = self.started.elapsed();
                if elapsed > Duration::from_secs(self.seconds) {
                    self.report();
                    return iced::exit();
                }
                // Erste Hälfte: gleichmäßig scrollen (wie Mausrad/Touchpad), zweite: Sprünge.
                if elapsed < Duration::from_secs(self.seconds / 2) {
                    operation::scroll_by(
                        SCROLL_ID,
                        scrollable::AbsoluteOffset { x: 0.0, y: 40.0 },
                    )
                } else {
                    self.phase += 1;
                    let target = ((self.phase * 7919) as usize % self.mails.len()) as f32 * ROW_H;
                    self.pending_jump = Some(Instant::now());
                    operation::scroll_to(
                        SCROLL_ID,
                        scrollable::AbsoluteOffset { x: None, y: Some(target) },
                    )
                }
            }
        }
    }

    fn row<'a>(&self, i: usize) -> Element<'a, Msg> {
        let m = &self.mails[i];
        container(column![
            row![
                text(m.sender.clone()).size(13),
                space::horizontal(),
                text(m.date.clone()).size(12)
            ],
            text(m.subject.clone()).size(13),
        ])
        .height(ROW_H)
        .padding([8, 12])
        .width(Length::Fill)
        .into()
    }

    fn view(&self) -> Element<'_, Msg> {
        let t0 = Instant::now();
        let total = self.mails.len();
        let content: Element<'_, Msg> = match self.mode {
            Mode::Virtual => {
                let first = ((self.offset / ROW_H).floor().max(0.0) as usize).min(total);
                let count = (self.viewport_h / ROW_H).ceil() as usize + 2;
                let last = (first + count).min(total);
                let mut col = column![space().height(first as f32 * ROW_H)];
                for i in first..last {
                    col = col.push(self.row(i));
                }
                col.push(space().height((total - last) as f32 * ROW_H))
                    .width(Length::Fill)
                    .into()
            }
            Mode::Naive => column((0..total).map(|i| self.row(i)))
                .width(Length::Fill)
                .into(),
        };
        let list = scrollable(content)
            .id(SCROLL_ID)
            .on_scroll(Msg::Scrolled)
            .height(Length::Fill);
        self.view_times.borrow_mut().push(t0.elapsed());
        list.into()
    }

    fn subscription(&self) -> Subscription<Msg> {
        window::frames().map(Msg::Frame)
    }

    fn report(&self) {
        fn stats(name: &str, v: &[Duration]) {
            if v.is_empty() {
                println!("{name}: keine Werte");
                return;
            }
            let mut s: Vec<f64> = v.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
            s.sort_by(f64::total_cmp);
            let p = |q: f64| s[((s.len() - 1) as f64 * q).round() as usize];
            println!(
                "{name}: n={} p50={:.2} ms p95={:.2} ms p99={:.2} ms max={:.2} ms",
                s.len(),
                p(0.5),
                p(0.95),
                p(0.99),
                s[s.len() - 1]
            );
        }
        println!(
            "== Modus {:?}, {} Zeilen, Renderer {}",
            self.mode,
            self.mails.len(),
            std::env::var("ICED_BACKEND").unwrap_or_else(|_| "wgpu (Standard)".into())
        );
        let gaps = &self.frame_gaps;
        let fps = if gaps.is_empty() {
            0.0
        } else {
            gaps.len() as f64 / gaps.iter().map(Duration::as_secs_f64).sum::<f64>()
        };
        println!("Bilder/s beim gleichmäßigen Scrollen: {fps:.1}");
        stats("Bildabstand", gaps);
        stats("Sprung bis nächstes Bild", &self.jump_gaps);
        stats("view()", &self.view_times.borrow());
        println!("RSS: {:.0} MiB", rss_mib());
    }
}

fn main() -> iced::Result {
    iced::application(App::new, App::update, App::view)
        .subscription(App::subscription)
        .window_size((1440.0, 900.0))
        .run()
}
