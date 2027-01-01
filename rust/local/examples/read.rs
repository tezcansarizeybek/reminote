//! `read <folder of the models> <picture>`: what it says.
use reminote_local::picture::{FINDER, READER, Reader, open, text};
use std::{env, fs, path::Path};

fn main() {
    let [dir, file] = [1, 2].map(|i| env::args().nth(i).expect("read <models> <picture>"));
    let model = |name: &str| fs::read(Path::new(&dir).join(name)).expect("the model");
    let reader = Reader::new(model(FINDER), model(READER)).expect("the models");
    let start = std::time::Instant::now();
    let lines = reader.lines(&open(&fs::read(file).expect("the picture")).expect("a picture"));
    println!("{}", text(lines.expect("text")));
    eprintln!("{:?}", start.elapsed());
}
