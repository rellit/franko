//! Adapter für Blitz (ADR 0002): Stylo für CSS, Taffy für Layout, Parley für Text, gezeichnet mit
//! `anyrender_vello_cpu`. Netz macht Blitz hier nie selbst: Der eigene [`NetProvider`] liefert
//! `data:`- und `cid:`-Inhalte sowie bereits geladene externe Inhalte und merkt sich den Rest.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, FontContext, local_name};
use blitz_html::HtmlDocument;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use blitz_traits::node_id::NodeId;
use blitz_traits::shell::{ColorScheme, Viewport};
use franko_core::selection::{paragraph_at, word_at};

use crate::{
    HtmlRenderer, MAX_HEIGHT, MAX_WIDTH, Measured, Page, Resources, Select, Selected, TILE_HEIGHT,
    Tile, WIDE, percent_decode, sanitize, tables,
};

/// Blitz mit eigener Schriftverwaltung (einmal angelegt, je Dokument geklont).
pub struct BlitzEngine {
    fonts: FontContext,
}

impl BlitzEngine {
    /// Schriften des Systems (für die App).
    pub fn with_system_fonts() -> Self {
        Self {
            fonts: FontContext::default(),
        }
    }

    /// Nur die übergebenen Schriften, für alle generischen Familien (Tests: gleiches Bild auf
    /// allen Plattformen).
    pub fn with_fonts(fonts: &[&[u8]]) -> Self {
        use parley::fontique::{Blob, Collection, CollectionOptions, GenericFamily, SourceCache};
        let mut ctx = FontContext {
            source_cache: SourceCache::new_shared(),
            collection: Collection::new(CollectionOptions {
                shared: false,
                system_fonts: false,
            }),
        };
        let mut families = Vec::new();
        for font in fonts {
            let decoded = blitz_dom::decode_font_bytes(font).into_owned();
            let registered = ctx
                .collection
                .register_fonts(Blob::new(Arc::new(decoded) as _), None);
            families.extend(registered.iter().map(|(id, _)| *id));
        }
        for generic in [
            GenericFamily::SansSerif,
            GenericFamily::Serif,
            GenericFamily::Monospace,
            GenericFamily::SystemUi,
            GenericFamily::Cursive,
            GenericFamily::Fantasy,
        ] {
            ctx.collection
                .append_generic_families(generic, families.iter().copied());
        }
        Self { fonts: ctx }
    }
}

/// Ein geladenes Dokument.
pub struct BlitzDocument {
    doc: HtmlDocument,
    width_px: u32,
    scale: f32,
    height: f32,
    /// Hat die Auswahl einen Anfang? (Blitz verrät es nicht.)
    anchored: bool,
}

impl BlitzEngine {
    /// Parst und layoutet bereinigtes HTML in dieser Breite (logische Pixel).
    fn build(&self, html: &str, page: &Page, width: f32, scale: f32) -> Built {
        let width_px = (width * scale).round().max(1.0) as u32;
        let tile_px = (TILE_HEIGHT * scale).ceil() as u32;
        let provider = Arc::new(Provider {
            resources: page.resources.clone(),
            external: Mutex::new(Vec::new()),
            answered: AtomicUsize::new(0),
        });
        let config = DocumentConfig {
            viewport: Some(Viewport::new(width_px, tile_px, scale, ColorScheme::Light)),
            net_provider: Some(provider.clone()),
            font_ctx: Some(self.fonts.clone()),
            ..Default::default()
        };
        let mut doc = HtmlDocument::from_html(html, config);
        doc.resolve_at_time_origin();
        // Ressourcen werden synchron beantwortet, aber erst im nächsten Durchlauf eingebaut;
        // Stylesheets können weitere anfordern (Bilder, Schriften).
        for _ in 0..4 {
            let before = provider.answered.load(Ordering::Relaxed);
            doc.resolve_at_frame_time();
            if provider.answered.load(Ordering::Relaxed) == before {
                break;
            }
        }
        // Erst jetzt gelten alle Stylesheets. Die Hüllen können Regeln wie `tr > td` anders
        // greifen lassen, deshalb höchstens dreimal nachsehen.
        for _ in 0..3 {
            if !tables::add_anonymous_boxes(&mut doc) {
                break;
            }
            // Was Blitz beim ersten Mal weggelassen hat, gilt dort als fertig: alles neu aufbauen.
            doc.set_incremental_layout(false);
            doc.resolve_at_frame_time();
            doc.set_incremental_layout(true);
        }
        Built { doc, provider }
    }
}

/// Ein gelayoutetes Dokument samt seinen Anfragen nach Ressourcen.
struct Built {
    doc: HtmlDocument,
    provider: Arc<Provider>,
}

impl HtmlRenderer for BlitzEngine {
    type Document = BlitzDocument;

    fn load(&mut self, page: &Page) -> (BlitzDocument, Measured) {
        let html = sanitize::clean(&page.html);
        let scale = page.scale.clamp(0.5, 4.0);
        let width = page.width.max(1.0);
        let mut built = self.build(&html, page, width, scale);
        // Schmaler als die Ersatzbreite, mit Regeln für kleine Bildschirme, und im Layout fehlt
        // Text: breit versuchen. Zeigt die breite Fassung mehr, gilt sie (die Anzeige scrollt).
        if width < WIDE && responsive(&html) {
            let narrow = Shown::of(&built.doc);
            if narrow.falls_apart() {
                let wide = self.build(&html, page, WIDE, scale);
                if Shown::of(&wide.doc).laid > narrow.laid {
                    tracing::debug!(width, "HTML zerfällt in schmaler Anzeige, breit gelayoutet");
                    built = wide;
                }
            }
        }
        let Built { doc, provider } = built;
        let root = doc.root_element().final_layout();
        let height = root
            .size
            .height
            .max(root.scroll_height())
            .clamp(1.0, MAX_HEIGHT);
        let content_width = (root.size.width + root.scroll_width())
            .max(width)
            .min(MAX_WIDTH);
        let width_px = (content_width * scale).round().max(1.0) as u32;
        let mut external = provider
            .external
            .lock()
            .map(|e| e.clone())
            .unwrap_or_default();
        external.sort();
        external.dedup();
        (
            BlitzDocument {
                doc,
                width_px,
                scale,
                height,
                anchored: false,
            },
            Measured {
                height,
                width: width_px as f32 / scale,
                external,
            },
        )
    }

    fn tile(&mut self, d: &mut BlitzDocument, index: u32) -> Option<Tile> {
        let top = index as f32 * TILE_HEIGHT;
        if top >= d.height {
            return None;
        }
        let height = (d.height - top).min(TILE_HEIGHT);
        let height_px = (height * d.scale).ceil().max(1.0) as u32;
        d.doc.set_viewport_scroll(blitz_dom::Point {
            x: 0.0,
            y: f64::from(top),
        });
        let mut renderer = VelloCpuImageRenderer::new(d.width_px, height_px);
        let mut rgba = Vec::new();
        let scale = f64::from(d.scale);
        let (width_px, doc) = (d.width_px, &mut d.doc);
        renderer.render_to_vec(
            |scene| blitz_paint::paint_scene(scene, doc, scale, width_px, height_px, 0, 0),
            &mut rgba,
        );
        // vello liefert vormultipliziertes RGBA auf transparentem Grund: auf Weiß setzen.
        for px in rgba.as_chunks_mut::<4>().0 {
            let a = px[3];
            if a != 255 {
                let back = 255 - a;
                px[0] = px[0].saturating_add(back);
                px[1] = px[1].saturating_add(back);
                px[2] = px[2].saturating_add(back);
                px[3] = 255;
            }
        }
        Some(Tile {
            index,
            width: d.width_px,
            height: height_px,
            rgba,
        })
    }

    fn link_at(&self, d: &BlitzDocument, x: f32, y: f32) -> Option<String> {
        let hit = d.doc.hit(x, y)?;
        let mut id = Some(hit.node_id);
        while let Some(node_id) = id {
            let node = d.doc.get_node(node_id)?;
            if node.data.is_element_with_tag_name(&local_name!("a"))
                && let Some(href) = node.data.attr(local_name!("href"))
            {
                return Some(href.to_owned());
            }
            id = node.parent;
        }
        None
    }

    fn select(&mut self, d: &mut BlitzDocument, op: Select) -> Selected {
        let width = d.width_px as f32 / d.scale;
        let doc: &mut BaseDocument = &mut d.doc;
        let before = extent(doc);
        match op {
            Select::Start(x, y) => {
                let found = text_position(doc, width, x, y).or_else(|| nearest_position(doc, y));
                d.anchored = match found {
                    Some((node, offset)) => {
                        doc.set_text_selection(node, offset, node, offset);
                        true
                    }
                    None => {
                        doc.clear_text_selection();
                        false
                    }
                };
            }
            Select::Extend(x, y) => {
                let found = text_position(doc, width, x, y).or_else(|| nearest_position(doc, y));
                if let Some((node, offset)) = found {
                    if d.anchored {
                        doc.update_selection_focus(node, offset);
                    } else {
                        doc.set_text_selection(node, offset, node, offset);
                        d.anchored = true;
                    }
                }
            }
            Select::Word(x, y) | Select::Paragraph(x, y) => {
                let found = text_position(doc, width, x, y).and_then(|(node, offset)| {
                    let text = inline_text(doc, node)?;
                    let range = match op {
                        Select::Word(..) => word_at(text, offset),
                        _ => paragraph_at(text, offset),
                    };
                    Some((node, range))
                });
                if let Some((node, range)) = found {
                    doc.set_text_selection(node, range.start, node, range.end);
                    d.anchored = true;
                }
            }
            Select::All => {
                let roots = inline_roots(doc);
                if let (Some(&first), Some(&last)) = (roots.first(), roots.last()) {
                    let len = inline_text(doc, last).map_or(0, str::len);
                    doc.set_text_selection(first, 0, last, len);
                    d.anchored = true;
                }
            }
            Select::Clear => {
                doc.clear_text_selection();
                d.anchored = false;
            }
        }
        let after = extent(doc);
        let changed = match (before, after) {
            (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
            (a, b) => a.or(b),
        };
        Selected {
            text: selected_text(doc),
            changed,
        }
    }
}

/// Textstelle (Inline-Wurzel, Byte-Versatz) an einem Punkt. Liegt der Punkt neben dem Text
/// (Rand, Lücke zwischen Absätzen), zählt die nächste Stelle darüber oder darunter. Blöcke ohne
/// echten Text (nur ein Bild) zählen nicht: mit ihnen liefert Blitz keine Auswahl.
fn text_position(doc: &BaseDocument, width: f32, x: f32, y: f32) -> Option<(NodeId, usize)> {
    const STEPS: [f32; 9] = [0.0, -8.0, 8.0, -16.0, 16.0, -24.0, 24.0, -32.0, 32.0];
    let mut xs: Vec<f32> = (0..=8).map(|i| width * i as f32 / 8.0).collect();
    xs.sort_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()));
    xs.insert(0, x);
    STEPS.iter().find_map(|dy| {
        xs.iter()
            .find_map(|px| doc.find_text_position(px.clamp(0.0, width), y + dy))
            .filter(|(node, _)| has_text(doc, *node))
    })
}

/// Hat die Inline-Wurzel Text außer Leerraum und eingebetteten Kästen (Bildern)?
fn has_text(doc: &BaseDocument, node: NodeId) -> bool {
    let Some(layout) = doc
        .get_node(node)
        .and_then(|n| n.element_data())
        .and_then(|e| e.inline_layout_data.as_ref())
    else {
        return false;
    };
    layout
        .text
        .char_indices()
        .any(|(i, c)| !c.is_whitespace() && !layout.is_inline_box_char(i))
}

/// Stelle für einen Punkt fern von jedem Text (große Lücke, unter dem letzten Absatz, über dem
/// ersten): Ende des letzten Absatzes, der oberhalb beginnt, sonst Anfang des ersten.
fn nearest_position(doc: &BaseDocument, y: f32) -> Option<(NodeId, usize)> {
    let roots = inline_roots(doc);
    let above = roots.iter().rev().find(|&&id| {
        doc.get_node(id)
            .is_some_and(|n| n.absolute_position(0.0, 0.0).y <= y)
    });
    match above {
        Some(&id) => Some((id, inline_text(doc, id).map_or(0, str::len))),
        None => roots.first().map(|&id| (id, 0)),
    }
}

/// Text einer Inline-Wurzel.
fn inline_text(doc: &BaseDocument, node: NodeId) -> Option<&str> {
    let layout = doc
        .get_node(node)?
        .element_data()?
        .inline_layout_data
        .as_ref()?;
    Some(layout.text.as_str())
}

/// Alle Inline-Wurzeln mit Text in Dokumentreihenfolge (auch anonyme Blöcke).
fn inline_roots(doc: &BaseDocument) -> Vec<NodeId> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root_element().id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        if node.flags.is_inline_root() && has_text(doc, id) {
            out.push(id);
        }
        let children = node
            .layout_children
            .borrow()
            .as_ref()
            .map_or_else(|| node.children.to_vec(), |c| c.to_vec());
        stack.extend(children.into_iter().rev());
    }
    out
}

/// Senkrechte Ausdehnung der Auswahl (oben, unten; logische Pixel), etwas großzügig.
fn extent(doc: &BaseDocument) -> Option<(f32, f32)> {
    doc.get_text_selection_ranges()
        .into_iter()
        .filter_map(|(id, _, _)| {
            let node = doc.get_node(id)?;
            let top = node.absolute_position(0.0, 0.0).y;
            Some((top, top + node.final_layout().size.height))
        })
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .map(|(top, bottom)| (top - 2.0, bottom + 2.0))
}

/// Ausgewählter Text, je Inline-Wurzel eine Zeile. (Blitz verbindet mit Leerzeichen.)
fn selected_text(doc: &BaseDocument) -> Option<String> {
    let parts: Vec<String> = doc
        .get_text_selection_ranges()
        .into_iter()
        .filter_map(|(id, start, end)| {
            let layout = doc
                .get_node(id)?
                .element_data()?
                .inline_layout_data
                .as_ref()?;
            let text = layout.text.get(start..end)?;
            let piece: String = text
                .char_indices()
                .filter(|(i, _)| !layout.is_inline_box_char(start + i))
                .map(|(_, c)| c)
                .collect();
            (!piece.is_empty()).then_some(piece)
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}

/// Hat die Mail Regeln, die von der Breite abhängen (`@media`, `<style media=…>`)? Nur dann
/// kann sie schmal anders aussehen als breit.
fn responsive(html: &str) -> bool {
    let lower = html.to_ascii_lowercase();
    lower.contains("@media") || lower.contains("media=")
}

/// Text einer Mail in Zeichen ohne Leerraum: was ihr CSS zeigen will und was davon im Layout
/// steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Shown {
    /// Text außerhalb von Elementen mit `display: none`.
    wanted: usize,
    /// Text in den Absätzen des Layouts.
    laid: usize,
}

impl Shown {
    fn of(doc: &BaseDocument) -> Self {
        let laid = inline_roots(doc)
            .into_iter()
            .filter_map(|id| {
                let layout = doc
                    .get_node(id)?
                    .element_data()?
                    .inline_layout_data
                    .as_ref()?;
                Some(
                    layout
                        .text
                        .char_indices()
                        .filter(|(i, c)| !c.is_whitespace() && !layout.is_inline_box_char(*i))
                        .count(),
                )
            })
            .sum();
        let mut wanted = 0;
        let mut stack = vec![doc.root_element().id];
        while let Some(id) = stack.pop() {
            let Some(node) = doc.get_node(id) else {
                continue;
            };
            if let Some(text) = node.text_data() {
                wanted += text.content.chars().filter(|c| !c.is_whitespace()).count();
                continue;
            }
            let shown = match node.display_style() {
                Some(display) => !display.is_none(),
                None => node.element_data().is_none(),
            };
            if shown {
                stack.extend(node.children.iter().copied());
            }
        }
        Self { wanted, laid }
    }

    /// Fehlt im Layout mehr als ein Fünftel des Texts, kann die Engine die Regeln der Mail nicht
    /// umsetzen – etwa Tabellenzellen, die schmal per `display: block` untereinander rutschen
    /// sollen: Blitz lässt sie samt Inhalt weg. Was die Mail selbst ausblendet, zählt nicht.
    fn falls_apart(&self) -> bool {
        self.laid * 5 < self.wanted * 4
    }
}

/// Beantwortet jede Anfrage sofort – auch Fehlschläge, sonst wartet Blitz ewig auf
/// Stylesheets.
struct Provider {
    resources: Arc<dyn Resources>,
    external: Mutex<Vec<String>>,
    answered: AtomicUsize,
}

impl NetProvider for Provider {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url;
        let text = url.as_str().to_owned();
        let data = match url.scheme() {
            "data" => data_url::DataUrl::process(&text)
                .ok()
                .and_then(|d| d.decode_to_vec().ok())
                .map(|(body, _)| body),
            "cid" => self.resources.cid(&percent_decode(url.path())),
            "http" | "https" => {
                let got = self.resources.external(&text);
                if got.is_none()
                    && let Ok(mut external) = self.external.lock()
                {
                    external.push(text.clone());
                }
                got
            }
            _ => None,
        };
        self.answered.fetch_add(1, Ordering::Relaxed);
        match data {
            Some(body) => handler.bytes(text, Bytes::from(body)),
            None => handler.error(text, "nicht verfügbar".into()),
        }
    }
}
