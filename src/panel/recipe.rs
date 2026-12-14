//! Local recipes contain only the choices the editor can make. Rebuild
//! from a known style and validate every value before changing the artwork.
use super::*;

pub(super) fn brush(text: &str) -> Option<Brush> {
    if text.len() != 1024 || !text.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let mut mask = [0; 512];
    for (i, byte) in mask.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
    }
    (mask != [0; 512]).then_some(Brush(mask))
}

pub fn encode(style: Style, mut s: Settings) -> String {
    let extended = s.directional || s.custom_ramp.is_some() || s.edge != 0.0 || s.dither != Dither::Default
        || s.color_kind == ColorKind::Gradient || s.gradient != Settings::default().gradient;
    let focused = s.adaptive || s.focus != Default::default();
    let version = if s.adaptive {
        "v5"
    } else if s.focus.brush.is_some() {
        "v4"
    } else if focused {
        "v3"
    } else if extended {
        "v2"
    } else {
        "v1"
    };
    let mut fields = vec![
        version.to_owned(),
        style.slug().to_owned(),
        s.cols.to_string(),
        s.look.medium().to_owned(),
        MarkChoice::of(&s).name().to_owned(),
        s.color_kind.name().to_owned(),
        s.shade_cells.to_string(),
    ];
    for tune in TUNES {
        let value = match tune {
            Tune::Dial(d) => d.value(&mut s).to_string(),
            _ => tune.value(&s),
        };
        fields.push(format!("{}={value}", tune.key()));
    }
    if extended || focused {
        // Keep the fixed positions used by Studio. Hex also preserves spaces,
        // separators and quotes across HTML attributes and project files.
        let ramp: String = s.custom_ramp.as_ref().map_or("", GlyphRamp::text)
            .bytes().map(|b| format!("{b:02x}")).collect();
        fields.push(format!("ramp={ramp}"));
        fields.push(format!("directional={}", s.directional));
        fields.push(format!("edge={}", s.edge));
        fields.push(format!("dither={}", s.dither.name()));
        for (key, rgb) in STOPS.into_iter().zip(s.gradient) {
            fields.push(format!("{key}={}", hex(rgb)));
        }
    }
    if focused {
        for dial in FOCUS {
            fields.push(format!("{}={}", dial.key(), dial.value(&mut s)));
        }
    }
    if s.adaptive {
        // Studio reads the optional manual brush through the end of the recipe.
        fields.push("adaptive=true".to_owned());
    }
    if let Some(brush) = s.focus.brush {
        let mask: String = brush.0.iter().map(|b| format!("{b:02x}")).collect();
        fields.push(format!("brush={mask}"));
    }
    fields.join("|")
}

pub fn decode(style: Style, text: &str) -> Option<Settings> {
    let mut fields = text.split('|');
    let version = fields.next()?;
    if !matches!(version, "v1" | "v2" | "v3" | "v4" | "v5") || fields.next()? != style.slug() {
        return None;
    }
    let cols = fields.next()?.parse().ok()?;
    if !COLUMNS.contains(&cols) {
        return None;
    }
    let mut s = style.settings(cols);
    let medium = fields.next()?;
    Look::ALL
        .into_iter()
        .find(|m| m.medium() == medium)?
        .set_medium(&mut s);
    let mark = fields.next()?;
    MarkChoice::ALL
        .into_iter()
        .find(|m| m.name() == mark)?
        .apply(&mut s);
    let palette = fields.next()?;
    s.color_kind = web_colours().find(|k| k.name() == palette)?;
    if version == "v1" && s.color_kind == ColorKind::Gradient {
        return None;
    }
    let shade = fields.next()?.parse().ok()?;
    if s.mark == Mark::Cells && shade != s.shade_cells {
        return None;
    }
    s.shade_cells = shade;
    for tune in TUNES {
        let (key, value) = fields.next()?.split_once('=')?;
        if key != tune.key() {
            return None;
        }
        match parse(key, value)? {
            Command::Dial(d, v) if d.range(s.look).contains(&v) => *d.value(&mut s) = v,
            Command::Switch(sw, on) => *sw.value(&mut s) = on,
            Command::Duo(side, rgb) => *side.value(&mut s) = rgb,
            _ => return None,
        }
    }
    if version != "v1" {
        let mut read = |key: &str| {
            let (name, value) = fields.next()?.split_once('=')?;
            (name == key).then_some(value)
        };
        let ramp = read("ramp")?;
        s.directional = read("directional")?.parse().ok()?;
        if (s.directional || !ramp.is_empty()) && (s.mark != Mark::Chars || !matches!(s.look, Look::Ansi | Look::Crt)) {
            return None;
        }
        if !ramp.is_empty() {
            if ramp.len() > 190 || ramp.len() % 2 != 0 || !ramp.bytes().all(|b| b.is_ascii_hexdigit()) {
                return None;
            }
            let bytes = (0..ramp.len()).step_by(2)
                .map(|i| u8::from_str_radix(&ramp[i..i + 2], 16).ok())
                .collect::<Option<Vec<_>>>()?;
            s.custom_ramp = Some(GlyphRamp::parse(std::str::from_utf8(&bytes).ok()?)?);
        }
        s.edge = read("edge")?.parse().ok()?;
        if !Dial::Edge.range(s.look).contains(&s.edge) {
            return None;
        }
        let method = read("dither")?;
        s.dither = Dither::ALL.into_iter().find(|m| m.name() == method)?;
        for (key, stop) in STOPS.into_iter().zip(&mut s.gradient) {
            *stop = parse_hex(read(key)?)?;
        }
        if matches!(version, "v3" | "v4" | "v5") {
            for dial in FOCUS {
                let value = read(dial.key())?.parse().ok()?;
                if !dial.range(s.look).contains(&value) {
                    return None;
                }
                *dial.value(&mut s) = value;
            }
        }
        if version == "v5" {
            if read("adaptive")? != "true" {
                return None;
            }
            s.adaptive = true;
            if let Some(field) = fields.next() {
                s.focus.brush = Some(brush(field.strip_prefix("brush=")?)?);
            }
        } else if version == "v4" {
            s.focus.brush = Some(brush(read("brush")?)?);
        }
    }
    fields.next().is_none().then_some(s)
}

#[cfg(target_arch = "wasm32")]
fn key(style: Style) -> String {
    format!("cosmic-archive.recipe.{}", style.slug())
}

pub fn load() -> [Option<Settings>; Style::ALL.len()] {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        return Style::ALL.map(|style| {
            let value = storage.get_item(&key(style)).ok()??;
            decode(style, &value)
        });
    }
    [None; Style::ALL.len()]
}

pub fn save(style: Style, settings: Settings) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) else {
            return false;
        };
        storage
            .set_item(&key(style), &encode(style, settings))
            .is_ok()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (style, settings);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_recipes_preserve_manual_settings() {
        for style in Style::ALL {
            let mut s = style.settings(512);
            s.adaptive = true;
            let plain = encode(style, s);
            assert!(plain.starts_with("v5|") && plain.ends_with("|adaptive=true"));
            assert!(decode(style, &plain) == Some(s));

            s.grain = 0.73;
            s.focus.x = 0.25;
            s.focus.strength = 0.6;
            for brush in [None, Some(Brush([0xab; 512]))] {
                s.focus.brush = brush;
                s.adaptive = false;
                let manual = encode(style, s);
                assert!(manual.starts_with(if brush.is_some() { "v4|" } else { "v3|" }));
                s.adaptive = true;
                let text = encode(style, s);
                let mut restored = decode(style, &text).unwrap();
                assert!(restored == s);
                assert_eq!(encode(style, restored), text);
                restored.adaptive = false;
                assert_eq!(encode(style, restored), manual);
            }
        }
    }

    #[test]
    fn adaptive_recipes_reject_invalid_fields() {
        let style = Style::ALL[0];
        let mut s = style.settings(512);
        s.adaptive = true;
        let text = encode(style, s);
        let base = text.strip_suffix("|adaptive=true").unwrap();
        for suffix in [
            "", "|adaptive=false", "|adaptive=1", "|adaptive=true|adaptive=true",
            "|adaptive=true|brush=ff", "|adaptive=true|mask=ff",
        ] {
            assert!(decode(style, &format!("{base}{suffix}")).is_none());
        }
        assert!(decode(style, &text.replacen("v5|", "v3|", 1)).is_none());
    }

    #[test]
    fn recipes_round_trip_and_reject_invalid_values() {
        for style in Style::ALL {
            let mut s = style.settings(512);
            s.grain = 0.73;
            s.duo_paper = [13, 17, 90];
            s.tone_gamma = 1.15;
            let text = encode(style, s);
            assert!(decode(style, &text) == Some(s), "{}", style.name());
            assert!(decode(style, &text.replace("grain=0.73", "grain=NaN")).is_none());
            assert!(decode(style, &text.replace("|512|", "|9000|")).is_none());
            assert!(decode(style, &format!("{text}|export=true")).is_none());
        }
    }
}
