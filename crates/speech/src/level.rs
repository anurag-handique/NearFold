//! Makes quiet speech louder. Recordings are often much quieter than a microphone at the mouth, and then the finder
//! does not notice that somebody speaks.

/// Sound is looked at in stretches of this many samples, two and a half seconds.
const STRETCH: usize = 40_000;
const FRAME: usize = 1_600;
/// How strong speech should be, as the root of the mean square.
const WANTED: f32 = 0.06;
/// Weaker than this is silence, whose noise is not worth more.
const SILENCE: f32 = 0.000_2;
const MOST: f32 = 60.0;
/// Rising takes a quarter of a second, so that it is not heard as a click.
const RISE: usize = 4_000;

/// Remembers how loud the last stretch was made.
pub struct Leveller {
    gain: f32,
}

impl Default for Leveller {
    fn default() -> Self {
        Self { gain: 1.0 }
    }
}

impl Leveller {
    /// Sound with 16,000 samples a second.
    pub fn level(&mut self, samples: &mut [f32]) {
        for stretch in samples.chunks_mut(STRETCH) {
            let mut frames: Vec<f32> = stretch
                .chunks(FRAME)
                .map(|frame| {
                    (frame.iter().map(|one| one * one).sum::<f32>() / frame.len() as f32).sqrt()
                })
                .collect();
            frames.sort_by(f32::total_cmp);
            // Not the very loudest, which may be a click.
            let strong = frames.get(frames.len() * 8 / 10).copied().unwrap_or(0.0);
            let next = if strong < SILENCE {
                self.gain
            } else {
                (WANTED / strong).clamp(0.5, MOST)
            };
            let before = self.gain;
            for (at, sample) in stretch.iter_mut().enumerate() {
                let gain = if next > before && at < RISE {
                    before + (next - before) * at as f32 / RISE as f32
                } else {
                    next
                };
                *sample = (*sample * gain).clamp(-1.0, 1.0);
            }
            self.gain = next;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(strength: f32, count: usize) -> Vec<f32> {
        (0..count)
            .map(|at| (at as f32 * 0.2).sin() * strength)
            .collect()
    }

    fn strength(samples: &[f32]) -> f32 {
        (samples.iter().map(|one| one * one).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn quiet_and_loud_parts_become_alike_and_silence_stays_silent() {
        let mut leveller = Leveller::default();
        let mut sound = tone(0.004, STRETCH);
        sound.extend(tone(0.9, STRETCH));
        sound.extend(vec![0.0; STRETCH]);
        leveller.level(&mut sound);
        for part in [&sound[RISE..STRETCH], &sound[STRETCH..2 * STRETCH]] {
            assert!((0.04..0.4).contains(&strength(part)), "{}", strength(part));
        }
        assert!(sound[2 * STRETCH..].iter().all(|one| *one == 0.0));
        assert!(sound.iter().all(|one| one.abs() <= 1.0));
        leveller.level(&mut []);
    }
}
