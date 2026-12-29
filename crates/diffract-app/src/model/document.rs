use std::path::PathBuf;

use diffract_core::Side;

use crate::editor::{Editor, TextState};

/// Where a document came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    /// `None` for pasted text and samples.
    pub path: Option<PathBuf>,
}

impl Source {
    pub fn named(name: impl Into<String>) -> Source {
        Source {
            name: name.into(),
            path: None,
        }
    }
}

/// One of the two documents.
#[derive(Default)]
pub struct Document {
    pub editor: Editor,
    pub source: Option<Source>,
    /// The editor works with `\n`; saving restores the file's own endings.
    has_crlf: bool,
    /// The text that was opened, pasted or saved last.
    saved: Option<TextState>,
}

/// A document's content at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Content {
    pub text: String,
    pub source: Option<Source>,
}

impl Document {
    pub fn set(&mut self, content: Content) {
        let Content { mut text, source } = content;
        self.has_crlf = text.contains("\r\n");
        if text.contains('\r') {
            text = text.replace("\r\n", "\n").replace('\r', "\n");
        }
        self.editor.set_text(text);
        self.source = source;
        self.saved = Some(self.editor.state());
    }

    /// Somebody changed the text, and no file has it like this.
    pub fn is_unsaved(&self) -> bool {
        !self.is_blank() && self.saved != Some(self.editor.state())
    }

    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    /// The text was saved as it was in this state, if it is this document's.
    pub fn mark_saved(&mut self, state: TextState) {
        if self.editor.knows(state) {
            self.saved = Some(state);
        }
    }

    pub fn content(&self) -> Content {
        Content {
            text: self.output(),
            source: self.source.clone(),
        }
    }

    pub fn text(&self) -> &str {
        self.editor.text()
    }

    pub fn is_blank(&self) -> bool {
        self.text().trim().is_empty()
    }

    /// The text with the document's own line endings.
    pub fn output(&self) -> String {
        if self.has_crlf {
            self.text().replace('\n', "\r\n")
        } else {
            self.text().to_string()
        }
    }

    /// Its name, or what the side is called.
    pub fn name(&self, side: Side) -> &str {
        self.source.as_ref().map_or(side.name(), |s| &s.name)
    }

    /// A name to save it under, when it has one of its own.
    pub fn file_name(&self) -> Option<&str> {
        let source = self.source.as_ref()?;
        (source.name != PASTED).then_some(source.name.as_str())
    }
}

/// The name of text that came from the clipboard.
pub const PASTED: &str = "pasted";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_returns_to_what_was_saved() {
        use crate::editor::Rewrite;
        let mut document = Document::default();
        assert!(!document.is_unsaved());
        document.set(Content {
            text: "[1]".into(),
            source: None,
        });
        let opened = document.editor.state();
        assert!(!document.is_unsaved());
        document.editor.rewrite(Rewrite::new("[2]".into()));
        assert!(document.is_unsaved());
        document.mark_saved(document.editor.state());
        assert!(!document.is_unsaved());
        document.mark_saved(opened);
        assert!(document.is_unsaved());
        // A state of another document.
        document.mark_saved(Editor::default().state());
        assert!(document.is_unsaved());
        document.editor.rewrite(Rewrite::new(" ".into()));
        assert!(!document.is_unsaved(), "there is nothing to lose");
    }

    #[test]
    fn line_endings_survive_editing() {
        let mut document = Document::default();
        for (text, inside) in [("{\r\n}\r\n", "{\n}\n"), ("{\n}", "{\n}")] {
            document.set(Content {
                text: text.into(),
                source: None,
            });
            assert_eq!(document.text(), inside);
            assert_eq!(document.output(), text);
        }
    }
}
