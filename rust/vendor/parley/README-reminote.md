parley 0.13.0 (https://github.com/linebender/parley, Apache-2.0 or MIT), which lays out the text in the app's window,
with one change, marked "Reminote" in src/editing/editor.rs: its editor can give parts of the text a style of their
own, set the wrapped lines of a list item in, and leave room before a paragraph (`PlainEditor::set_rich`).
