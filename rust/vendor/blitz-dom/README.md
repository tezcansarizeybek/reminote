blitz-dom 0.3.0-beta.6 (https://github.com/DioxusLabs/blitz, MIT or Apache-2.0), the renderer of the app's window,
with these changes, each marked "Reminote" where it is:

- A form control that is put in and taken out within one batch no longer ends the app.
- Letters typed into a new textarea before it is drawn are kept; its `value` is its first text.
- A textarea that grows while one writes shows its first lines again.
- A press whose default was prevented leaves the focus where it is: the buttons that format a text.
- `caret.rs`: an app can ask where the caret stands, set it, have it scrolled into view, and say what Enter writes.

To be dropped once the released version has the first two and a way to do the third.
