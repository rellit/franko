//! Adapter für Blitz (ADR 0002): Stylo für CSS, Taffy für Layout, Parley für Text, gezeichnet mit
//! `anyrender_vello_cpu`. Netz macht Blitz hier nie selbst: Der eigene [`NetProvider`] liefert
//! `data:`- und `cid:`-Inhalte sowie bereits geladene externe Inhalte und merkt sich den Rest.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{DocumentConfig, FontContext, local_name};
use blitz_html::HtmlDocument;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use blitz_traits::shell::{ColorScheme, Viewport};

use crate::{
    HtmlRenderer, MAX_HEIGHT, Measured, Page, Resources, TILE_HEIGHT, Tile, percent_decode,
    sanitize,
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
}

impl HtmlRenderer for BlitzEngine {
    type Document = BlitzDocument;

    fn load(&mut self, page: &Page) -> (BlitzDocument, Measured) {
        let html = sanitize::clean(&page.html);
        let scale = page.scale.clamp(0.5, 4.0);
        let width_px = (page.width.max(1.0) * scale).round().max(1.0) as u32;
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
        let mut doc = HtmlDocument::from_html(&html, config);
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
        let root = doc.root_element().final_layout();
        let height = root
            .size
            .height
            .max(root.scroll_height())
            .clamp(1.0, MAX_HEIGHT);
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
            },
            Measured { height, external },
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
