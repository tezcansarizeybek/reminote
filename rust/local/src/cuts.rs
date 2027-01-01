//! Cutting a recording into what the model for speech hears at once.

pub const RATE: usize = 16_000;

fn loudness(sound: &[f32]) -> f32 {
    (sound.iter().map(|s| s * s).sum::<f32>() / sound.len().max(1) as f32).sqrt()
}
/// The model makes up sentences where there is only the noise of a room.
pub fn is_quiet(sound: &[f32]) -> bool {
    sound.len() < RATE / 4 || sound.chunks(RATE / 10).map(loudness).fold(0., f32::max) < 0.004
}
/// Pieces the model can hear at once, cut where it is most quiet, with the second each begins at.
pub fn pieces(sound: &[f32]) -> Vec<(usize, &[f32])> {
    let (most, step) = (28 * RATE, RATE / 10);
    let (mut out, mut from) = (vec![], 0);
    while from < sound.len() {
        let rest = &sound[from..];
        let to = if rest.len() <= most {
            rest.len()
        } else {
            let early = most - 8 * RATE;
            let quiet = |n: &usize| loudness(&rest[early + n * step..early + (n + 3) * step]);
            let best = (0..(most - early) / step - 3).min_by(|a, b| quiet(a).total_cmp(&quiet(b)));
            early + best.unwrap_or(0) * step + step
        };
        out.push((from / RATE, &rest[..to]));
        from += to;
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cut_where_it_is_quiet() {
        let mut sound = vec![0.3; 60 * RATE];
        sound[25 * RATE..26 * RATE].fill(0.);
        let all = pieces(&sound);
        assert!(all.iter().all(|p| p.1.len() <= 28 * RATE));
        assert_eq!(all.iter().map(|p| p.1.len()).sum::<usize>(), sound.len());
        assert_eq!(all[1].0, 25);
        assert!(is_quiet(&sound[25 * RATE..26 * RATE]) && !is_quiet(&sound[..RATE]));
    }
}
