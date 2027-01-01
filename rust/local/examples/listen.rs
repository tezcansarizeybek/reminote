//! `listen <folder of the model> <sound> <language>`: what was said.
use reminote_local::{
    cuts::pieces,
    speech::{Listener, open},
};
use std::{env, fs, path::Path};

fn main() {
    let [dir, file, language] = [1, 2, 3].map(|i| {
        env::args()
            .nth(i)
            .expect("listen <model> <sound> <language>")
    });
    let part = |name: &str| fs::read(Path::new(&dir).join(name)).expect("the model");
    let words = String::from_utf8(part("base-tokens.txt")).expect("the words");
    let listener = Listener::new(
        part("base-encoder.int8.onnx"),
        part("base-decoder.int8.onnx"),
        &words,
    );
    let listener = listener.expect("the model");
    let ending = file.rsplit('.').next().unwrap_or_default();
    let sound = open(fs::read(&file).expect("the sound"), ending).expect("sound");
    for (at, piece) in pieces(&sound) {
        let start = std::time::Instant::now();
        let text = listener.write(piece, &language).expect("text");
        println!("[{:02}:{:02}] {text}", at / 60, at % 60);
        eprintln!("{:?}", start.elapsed());
    }
}
