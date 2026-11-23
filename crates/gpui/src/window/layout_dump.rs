//! Developer tooling: every element's bounds, nesting, source location and text for one
//! frame, as JSON, so a test can read a window the way it would read a DOM. Armed with
//! [`crate::Window::capture_layout`], read with [`crate::Window::debug_layout_json`].

use std::panic::Location;

use crate::{Bounds, Pixels, SharedString};

struct Record {
    depth: usize,
    source: Option<&'static Location<'static>>,
    id: Option<String>,
    bounds: Bounds<Pixels>,
    text: Option<SharedString>,
    text_size: Option<crate::Size<Pixels>>,
}

#[derive(Default)]
pub(crate) struct LayoutCapture {
    records: Vec<Record>,
    depth: usize,
    current: Option<usize>,
}

impl LayoutCapture {
    /// Returns the element this one sits in, for [`Self::leave`].
    pub(crate) fn enter(
        &mut self,
        source: Option<&'static Location<'static>>,
        id: Option<String>,
        bounds: Bounds<Pixels>,
    ) -> Option<usize> {
        self.records.push(Record { depth: self.depth, source, id, bounds, text: None, text_size: None });
        self.depth += 1;
        std::mem::replace(&mut self.current, Some(self.records.len() - 1))
    }

    pub(crate) fn leave(&mut self, parent: Option<usize>) {
        self.depth -= 1;
        self.current = parent;
    }

    /// Text for the element being laid out now, and the size it measured at, which can be
    /// smaller than the element's box.
    pub(crate) fn note_text(&mut self, text: &SharedString, size: Option<crate::Size<Pixels>>) {
        if let Some(i) = self.current {
            self.records[i].text = Some(text.clone());
            self.records[i].text_size = size;
        }
    }

    pub(crate) fn into_json(self, viewport: crate::Size<Pixels>, scale: f32) -> String {
        let elements: Vec<serde_json::Value> = self
            .records
            .into_iter()
            .map(|r| {
                serde_json::json!({
                    "depth": r.depth,
                    "source": r.source.map(|l| format!("{}:{}", l.file(), l.line())),
                    "id": r.id,
                    "bounds": [r.bounds.origin.x.0, r.bounds.origin.y.0, r.bounds.size.width.0, r.bounds.size.height.0],
                    "text": r.text.as_ref().map(|t| t.as_ref()),
                    "text_size": r.text_size.map(|s| [s.width.0, s.height.0]),
                })
            })
            .collect();
        serde_json::json!({
            "viewport": [viewport.width.0, viewport.height.0],
            "scale": scale,
            "elements": elements,
        })
        .to_string()
    }
}
