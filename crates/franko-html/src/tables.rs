//! Anonyme Tabellenboxen (CSS 2.1, 17.2.1), die Blitz nicht selbst bildet (Backlog B7).
//!
//! Viele Mails geben Tabellenzellen `display: block`, damit sie auf schmalen Bildschirmen
//! untereinander rutschen – manche in jeder Breite. Browser packen solche Kinder einer Zeile in
//! eine unsichtbare Zelle; Blitz lässt sie samt Inhalt weg. Hier bekommen sie nach dem Stylen eine
//! Hülle mit `display: table-cell`, unter Tabelle und Zeilengruppe dazu eine Zeile. Entfällt,
//! sobald Blitz anonyme Tabellenboxen kann.

use blitz_dom::{BaseDocument, CopyStyleGetters as _, QualName, local_name, ns};
use blitz_traits::node_id::NodeId;
use style::values::specified::box_::{DisplayInside, DisplayOutside};

/// Aufeinanderfolgende Kinder eines Tabellenteils, die zusammen eine Hülle brauchen.
struct Run {
    nodes: Vec<NodeId>,
    /// Unter Tabelle oder Zeilengruppe: Es fehlt auch die Zeile.
    needs_row: bool,
}

/// Hüllt ein, was Blitz sonst verwirft. `true`: Das Dokument muss neu gestylt werden.
pub(crate) fn add_anonymous_boxes(doc: &mut BaseDocument) -> bool {
    let runs = runs(doc);
    if runs.is_empty() {
        return false;
    }
    let blocks: Vec<NodeId> = runs
        .iter()
        .flat_map(|r| r.nodes.iter().copied())
        .filter(|id| is_block(doc, *id))
        .collect();
    let mut m = doc.mutate();
    // Eine Regel wie `tr > td { display: block }` griffe in der Hülle nicht mehr.
    for id in blocks {
        m.set_style_property(id, "display", "block");
    }
    for run in runs {
        // Eigener Elementname, damit Regeln der Mail (`td { … }`) die Hülle nicht treffen.
        let cell = m.create_element(name("franko-cell"), Vec::new());
        m.set_attribute(cell, style_attribute(), "display:table-cell");
        let outer = if run.needs_row {
            let row = m.create_element(name("franko-row"), Vec::new());
            m.set_attribute(row, style_attribute(), "display:table-row");
            m.append_children(row, &[cell]);
            row
        } else {
            cell
        };
        if let Some(first) = run.nodes.first() {
            m.insert_nodes_before(*first, &[outer]);
        }
        m.append_children(cell, &run.nodes);
    }
    true
}

fn name(local: &str) -> QualName {
    QualName::new(None, ns!(html), local.into())
}

fn style_attribute() -> QualName {
    QualName::new(None, ns!(), local_name!("style"))
}

fn runs(doc: &BaseDocument) -> Vec<Run> {
    let mut out = Vec::new();
    let mut stack = vec![doc.root_element().id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        stack.extend(node.children.iter().copied());
        let needs_row = match node.display_style().map(|d| d.inside()) {
            Some(DisplayInside::TableRow) => false,
            Some(
                DisplayInside::Table
                | DisplayInside::TableRowGroup
                | DisplayInside::TableHeaderGroup
                | DisplayInside::TableFooterGroup,
            ) => true,
            _ => continue,
        };
        let mut nodes = Vec::new();
        for &child in &node.children {
            match kind(doc, child) {
                Child::Misfit => nodes.push(child),
                Child::Invisible => {}
                Child::Part => flush(&mut nodes, needs_row, &mut out),
            }
        }
        flush(&mut nodes, needs_row, &mut out);
    }
    out
}

fn flush(nodes: &mut Vec<NodeId>, needs_row: bool, out: &mut Vec<Run>) {
    if !nodes.is_empty() {
        out.push(Run {
            nodes: std::mem::take(nodes),
            needs_row,
        });
    }
}

enum Child {
    /// Tabellenteil: Blitz layoutet ihn.
    Part,
    /// Kein Tabellenteil: Blitz ließe ihn weg.
    Misfit,
    /// Leerraum, Kommentar, ausgeblendet, absolut positioniert: trennt nichts, braucht nichts.
    Invisible,
}

fn kind(doc: &BaseDocument, id: NodeId) -> Child {
    let Some(node) = doc.get_node(id) else {
        return Child::Invisible;
    };
    // Text direkt in einem Tabellenteil, etwa in `<td style="display: table">`.
    if let Some(text) = node.text_data() {
        return if text.content.trim().is_empty() {
            Child::Invisible
        } else {
            Child::Misfit
        };
    }
    let (Some(display), Some(style)) = (node.display_style(), node.primary_styles()) else {
        return Child::Invisible;
    };
    if !node.is_element()
        || display.outside() == DisplayOutside::None
        || style.clone_position().is_absolutely_positioned()
    {
        return Child::Invisible;
    }
    match display.inside() {
        DisplayInside::None => Child::Invisible,
        DisplayInside::TableRowGroup
        | DisplayInside::TableHeaderGroup
        | DisplayInside::TableFooterGroup
        | DisplayInside::TableRow
        | DisplayInside::TableCell
        | DisplayInside::TableColumn
        | DisplayInside::TableColumnGroup
        | DisplayInside::Contents => Child::Part,
        _ => Child::Misfit,
    }
}

fn is_block(doc: &BaseDocument, id: NodeId) -> bool {
    doc.get_node(id)
        .and_then(|n| n.display_style())
        .is_some_and(|d| d.outside() == DisplayOutside::Block && d.inside() == DisplayInside::Flow)
}
