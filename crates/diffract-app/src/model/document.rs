use std::path::{Path, PathBuf};

use diffract_core::{encode_text, Encoding, Side};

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

    pub fn file(path: &Path) -> Source {
        let name = path.file_name().unwrap_or(path.as_os_str());
        Source {
            name: name.to_string_lossy().into_owned(),
            path: Some(path.to_path_buf()),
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
    /// How the file it came from is stored; saving keeps that too.
    encoding: Encoding,
    /// The text that was opened, pasted or saved last.
    saved: Option<TextState>,
}

/// A document's content at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Content {
    pub text: String,
    pub source: Option<Source>,
    pub encoding: Encoding,
}

impl Document {
    pub fn new(content: Content) -> Document {
        let Content {
            mut text,
            source,
            encoding,
        } = content;
        let has_crlf = text.contains("\r\n");
        if text.contains('\r') {
            text = text.replace("\r\n", "\n").replace('\r', "\n");
        }
        let editor = Editor::new(text);
        Document {
            saved: Some(editor.state()),
            editor,
            source,
            has_crlf,
            encoding,
        }
    }

    /// Somebody changed the text, and no file has it like this.
    pub fn is_unsaved(&self) -> bool {
        !self.is_blank() && self.saved != Some(self.editor.state())
    }

    /// No file has the text, although nobody changed it since it came.
    pub fn mark_unsaved(&mut self) {
        self.saved = None;
    }

    /// The text was saved as it was in this state, if it is this document's.
    /// From now on it belongs to the file at `path`.
    pub fn mark_saved(&mut self, state: TextState, path: &Path) {
        if self.editor.knows(state) {
            self.saved = Some(state);
            self.source = Some(Source::file(path));
        }
    }

    pub fn has_content(&self, content: &Content) -> bool {
        self.source == content.source && self.output() == content.text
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

    /// What to write to its file.
    pub fn to_bytes(&self) -> Vec<u8> {
        encode_text(self.output(), self.encoding)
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
        document = Document::new(Content {
            text: "[1]".into(),
            ..Content::default()
        });
        let path = Path::new("folder/new.json");
        let opened = document.editor.state();
        assert!(!document.is_unsaved());
        document.editor.rewrite(Rewrite::new("[2]".into()));
        assert!(document.is_unsaved());
        document.mark_saved(document.editor.state(), path);
        assert_eq!(document.name(Side::Left), "new.json");
        assert!(!document.is_unsaved());
        document.mark_saved(opened, path);
        assert!(document.is_unsaved());
        // A state of another document.
        document.mark_saved(Editor::default().state(), path);
        assert!(document.is_unsaved());
        document.editor.rewrite(Rewrite::new(" ".into()));
        assert!(!document.is_unsaved(), "there is nothing to lose");
    }

    #[test]
    fn line_endings_survive_editing() {
        for (text, inside) in [("{\r\n}\r\n", "{\n}\n"), ("{\n}", "{\n}")] {
            let document = Document::new(Content {
                text: text.into(),
                ..Content::default()
            });
            assert_eq!(document.text(), inside);
            assert_eq!(document.output(), text);
        }
    }
}
