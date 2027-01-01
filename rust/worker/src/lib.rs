//! What web/worker.js of the app runs: a model stays loaded from one question to the next.
use reminote_local::{pages::Document, picture, speech};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Reader(picture::Reader);
#[wasm_bindgen]
impl Reader {
    #[wasm_bindgen(constructor)]
    pub fn new(finder: Vec<u8>, reader: Vec<u8>) -> Result<Self, String> {
        picture::Reader::new(finder, reader).map(Self)
    }
    pub fn read(&self, file: &[u8]) -> Result<String, String> {
        Ok(picture::text(self.0.lines(&picture::open(file)?)?))
    }
    /// A scanned PDF, page by page.
    pub fn read_pages(&self, file: Vec<u8>) -> Result<String, String> {
        self.0.pages(&Document::open(file).ok_or("No PDF")?)
    }
}
#[wasm_bindgen]
pub struct Listener(speech::Listener);
#[wasm_bindgen]
impl Listener {
    #[wasm_bindgen(constructor)]
    pub fn new(encoder: Vec<u8>, decoder: Vec<u8>, words: &str) -> Result<Self, String> {
        speech::Listener::new(encoder, decoder, words).map(Self)
    }
    pub fn write(&self, sound: &[f32], language: &str) -> Result<String, String> {
        self.0.write(sound, language)
    }
}
/// The sound of a file, for a [`Listener`].
#[wasm_bindgen]
pub fn sound(file: Vec<u8>, ending: &str) -> Result<Vec<f32>, String> {
    speech::open(file, ending)
}
