// The browser's side of src/rich/browser.rs. The editor (web/src/rich.ts) is fetched when the first note is opened.
let library;
export async function mountRich(element, markdown, hint, label, changed, state, picture, keep) {
  library ??= import(new URL('rich.js', document.baseURI).href).catch((e) => {
    library = undefined;
    throw e;
  });
  return (await library).mount(element, markdown, hint, label, { changed, state, picture, keep });
}
