#[cfg(windows)]
pub fn play(id: usize) {
    use std::sync::OnceLock;
    #[link(name = "winmm")]
    unsafe extern "system" {
        fn PlaySoundW(sound: *const u8, module: *mut std::ffi::c_void, flags: u32) -> i32;
    }
    static SOUNDS: [OnceLock<Vec<u8>>; 6] = [const { OnceLock::new() }; 6];
    let data = SOUNDS
        .get(id)
        .map_or(std::ptr::null(), |s| s.get_or_init(|| wave(id)).as_ptr());
    // SND_MEMORY requires storage that outlives asynchronous playback.
    let flags = if data.is_null() {
        0
    } else {
        0x07 | if id == 0 { 8 } else { 0 }
    };
    unsafe {
        PlaySoundW(data, std::ptr::null_mut(), flags);
    }
}
#[cfg(not(windows))]
pub fn play(_: usize) {}
#[cfg(any(windows, test))]
fn wave(id: usize) -> Vec<u8> {
    use std::f32::consts::TAU;
    let notes: &[f32] = match id {
        0 => &[
            293.66, 440., 554.37, 493.88, 369.99, 329.63, 440., 293.66, 246.94, 369.99, 440.,
            554.37, 659.25, 493.88, 329.63, 293.66,
        ],
        1 => &[505., 587., 478.],
        2 => &[392.],
        3 => &[493.88],
        4 => &[587.33],
        _ => &[739.99],
    };
    let count = match id {
        0 => 14500,
        1 => 3600,
        _ => 5500,
    };
    let size = (notes.len() * count * 2) as u32;
    let mut out = b"RIFF".to_vec();
    out.extend((size + 36).to_le_bytes());
    out.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    out.extend(22050u32.to_le_bytes());
    out.extend(44100u32.to_le_bytes());
    out.extend(b"\x02\0\x10\0data");
    out.extend(size.to_le_bytes());
    for freq in notes {
        for j in 0..count {
            let u = j as f32 / count as f32;
            let phase = TAU * freq * j as f32 / 22050.;
            let value = if id == 1 {
                let a = phase * (1.18 - 0.25 * u);
                (a.sin() + 0.48 * (a * 2.).sin() + 0.22 * (a * 3.).sin())
                    * (u * std::f32::consts::PI).sin().powi(3)
            } else {
                (phase.sin() + 0.26 * (phase * 2.).sin() + 0.09 * (phase * 3.).sin())
                    * (u * 28.).min(1.)
                    * (1. - u).powi(3)
            };
            out.extend(((value * 3600.) as i16).to_le_bytes())
        }
    }
    out
}
#[cfg(test)]
mod tests {
    #[test]
    fn pcm() {
        for i in 0..6 {
            let data = super::wave(i);
            assert_eq!(
                data.len(),
                44 + u32::from_le_bytes(data[40..44].try_into().unwrap()) as usize
            )
        }
    }
}
