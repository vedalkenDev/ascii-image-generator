use super::{shape::coverage, Cell, Tone};

pub(super) fn compose(cells: &mut [Cell], cols: usize, tones: &[Tone], ramp: &[char]) {
    if cols == 0 || cells.len() != tones.len() {
        return;
    }
    // Cache template coverage once per conversion, including refined glyphs
    // outside the ramp. Only ramp members can be replacement characters.
    let ink: [f32; 128] = std::array::from_fn(|i| coverage(i as u8 as char));
    let mut allowed = [false; 128];
    for &ch in ramp.iter().filter(|ch| ch.is_ascii_graphic()) {
        allowed[ch as usize] = true;
    }
    for (y, row) in cells.chunks_mut(cols).enumerate() {
        let start = y * cols;
        let line = &tones[start..start + row.len()];
        vary_runs(row, line, ramp, &ink);

        let mut x = 0;
        while x + 1 < row.len() {
            let a = row[x].ch;
            let b = row[x + 1].ch;
            if !a.is_ascii_graphic() || !b.is_ascii_graphic() {
                x += 1;
                continue;
            }
            let left = line[x].1;
            let right = line[x + 1].1;
            let ridge = x > 0
                && x + 2 < row.len()
                && left - line[x - 1].1 > 0.16
                && right - line[x + 2].1 > 0.16;
            let i = start + x;
            let horizontal = i >= cols && i + cols + 1 < tones.len() && {
                let dy = tones[i + cols].1 - tones[i - cols].1;
                let next = tones[i + cols + 1].1 - tones[i - cols + 1].1;
                dy.abs() >= 0.2
                    && next.abs() >= 0.2
                    && dy.signum() == next.signum()
                    && (left - right).abs() < 0.06
            };
            let pairs = if ridge {
                // Point the stems toward the stronger neighbouring row.
                let below = i >= cols
                    && i + cols + 1 < tones.len()
                    && tones[i + cols].1 + tones[i + cols + 1].1
                        > tones[i - cols].1 + tones[i - cols + 1].1;
                if below {
                    [('(', ')'), ('p', 'q'), ('b', 'd')]
                } else {
                    [('(', ')'), ('b', 'd'), ('p', 'q')]
                }
            } else if horizontal {
                [('-', '-'), ('_', '_'), ('=', '=')]
            } else {
                x += 1;
                continue;
            };
            let fits = |old: char, new: char| {
                allowed[new as usize] && (ink[old as usize] - ink[new as usize]).abs() <= 0.055
            };
            if let Some((l, r)) = pairs.into_iter().find(|&(l, r)| fits(a, l) && fits(b, r)) {
                row[x].ch = l;
                row[x + 1].ch = r;
                x += 2;
            } else {
                x += 1;
            }
        }
    }
}

fn vary_runs(row: &mut [Cell], line: &[Tone], ramp: &[char], ink: &[f32; 128]) {
    let mut x = 0;
    while x < row.len() {
        let ch = row[x].ch;
        let first = x;
        while x < row.len() && row[x].ch == ch {
            x += 1;
        }
        if !ch.is_ascii_graphic() || x - first < 7 {
            continue;
        }
        let density = ink[ch as usize];
        let alternate = ramp
            .iter()
            .copied()
            .filter(|&c| c.is_ascii_graphic() && c != ch)
            .min_by(|&a, &b| {
                (ink[a as usize] - density)
                    .abs()
                    .total_cmp(&(ink[b as usize] - density).abs())
            })
            .filter(|&c| (ink[c as usize] - density).abs() <= 0.025);
        let Some(other) = alternate else { continue };
        // Place a single accent at a local tone extreme, leaving a
        // buffer on both sides even when consecutive windows vary.
        for i in (first..=x - 7).step_by(7) {
            let mut lo = i + 1;
            let mut hi = lo;
            for j in i + 2..i + 6 {
                if line[j].1 < line[lo].1 {
                    lo = j;
                }
                if line[j].1 > line[hi].1 {
                    hi = j;
                }
            }
            if (0.008..=0.075).contains(&(line[hi].1 - line[lo].1)) {
                let at = if ink[other as usize] < density {
                    lo
                } else {
                    hi
                };
                row[at].ch = other;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{photo::ink_ramp, Charset};
    use super::*;

    fn render(input: &str, cols: usize, levels: &[f32], charset: Charset) -> String {
        let mut cells: Vec<_> = input
            .chars()
            .enumerate()
            .map(|(i, ch)| Cell {
                compact: false, paper: None,
                ch,
                color: [i as u8, 12, 34],
            })
            .collect();
        let tones: Vec<_> = levels.iter().map(|&t| ([0.; 3], t)).collect();
        let ramp = ink_ramp(charset);
        compose(&mut cells, cols, &tones, ramp);
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                assert_eq!(c.color, [i as u8, 12, 34]);
                assert!(ramp.contains(&c.ch));
                c.ch
            })
            .collect()
    }

    #[test]
    fn encloses_a_narrow_ridge_only_with_available_pairs() {
        let levels = [0., 0.4, 0.4, 0.];
        assert_eq!(render(" ?? ", 4, &levels, Charset::Alphanumeric), " () ");
        assert_eq!(render(" ?? ", 4, &levels, Charset::Punctuation), " ?? ");
    }

    #[test]
    fn continues_horizontal_edges_but_respects_gaps_and_polarity() {
        let levels = [
            0., 0., 0., 0., 1., 0.3, 0.3, 0.3, 0.3, 0.3, 1., 1., 1., 1., 0.,
        ];
        assert_eq!(
            render("     :: ::     ", 5, &levels, Charset::Punctuation),
            "     -- ::     "
        );
    }

    #[test]
    fn breaks_repetition_at_a_subtle_highlight_only_inside_a_long_run() {
        let charset = Charset::Alphanumeric;
        let levels = [0.5, 0.5, 0.5, 0.52, 0.5, 0.5, 0.5];
        assert_eq!(render("IIIIIII", 7, &levels, charset), "IIIlIII");
        assert_eq!(render("IIIIIII", 7, &[0.5; 7], charset), "IIIIIII");
        assert_eq!(render("IIIIIII", 4, &levels, charset), "IIIIIII");
    }
}
