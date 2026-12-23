//! Reads the package and split names from an APK's binary `AndroidManifest.xml`.

const STRING_POOL: u16 = 0x0001;
const XML: u16 = 0x0003;
const START_ELEMENT: u16 = 0x0102;
const UTF8: u32 = 1 << 8;
const NONE: u32 = u32::MAX;

/// What the root element says about an APK.
#[derive(Debug, PartialEq, Eq)]
pub struct Identity {
    pub package: String,
    pub split: Option<String>,
}

fn u16_at(data: &[u8], at: usize) -> Option<usize> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?) as usize)
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Returns `None` for anything that isn't a well-formed Android manifest.
pub fn identity(data: &[u8]) -> Option<Identity> {
    if u16_at(data, 0)? != XML as usize {
        return None;
    }
    let mut at = u16_at(data, 2)?;
    let mut pool = None;
    loop {
        let size = u32_at(data, at + 4)? as usize;
        if size < 8 {
            return None;
        }
        let chunk = data.get(at..at.checked_add(size)?)?;
        match u16_at(chunk, 0)? as u16 {
            STRING_POOL => pool = Some(chunk),
            START_ELEMENT => return root(chunk, pool?),
            _ => {}
        }
        at += size;
    }
}

fn root(chunk: &[u8], pool: &[u8]) -> Option<Identity> {
    let body = u16_at(chunk, 2)?;
    if string(pool, u32_at(chunk, body + 4)?)? != "manifest" {
        return None;
    }
    let first = body + u16_at(chunk, body + 8)?;
    let size = u16_at(chunk, body + 10)?;
    let (mut package, mut split) = (None, None);
    for i in 0..u16_at(chunk, body + 12)? {
        let attribute = first + i * size;
        // `package` and `split` have no namespace, unlike every android: attribute.
        if u32_at(chunk, attribute)? != NONE {
            continue;
        }
        let value = || string(pool, u32_at(chunk, attribute + 8)?);
        match string(pool, u32_at(chunk, attribute + 4)?)?.as_str() {
            "package" => package = value(),
            "split" => split = value(),
            _ => {}
        }
    }
    Some(Identity {
        package: package?,
        split,
    })
}

fn string(pool: &[u8], index: u32) -> Option<String> {
    if index >= u32_at(pool, 8)? {
        return None;
    }
    let offsets = u16_at(pool, 2)?;
    let start = u32_at(pool, 20)? as usize;
    let offset = u32_at(pool, offsets + index as usize * 4)? as usize;
    let mut at = start.checked_add(offset)?;
    if u32_at(pool, 16)? & UTF8 != 0 {
        // The UTF-16 length, then the UTF-8 length. Each takes one or two bytes.
        let mut length = 0;
        for _ in 0..2 {
            length = *pool.get(at)? as usize;
            at += 1;
            if length & 0x80 != 0 {
                length = (length & 0x7f) << 8 | *pool.get(at)? as usize;
                at += 1;
            }
        }
        String::from_utf8(pool.get(at..at + length)?.to_vec()).ok()
    } else {
        let length = u16_at(pool, at)?;
        // A longer string sets the top bit. No package name is that long.
        if length & 0x8000 != 0 {
            return None;
        }
        let units: Option<Vec<u16>> = (0..length)
            .map(|i| u16_at(pool, at + 2 + i * 2).map(|unit| unit as u16))
            .collect();
        String::from_utf16(&units?).ok()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn chunk(kind: u16, header: &[u8], body: &[u8]) -> Vec<u8> {
        let mut out = kind.to_le_bytes().to_vec();
        out.extend((8 + header.len() as u16).to_le_bytes());
        out.extend((8 + header.len() as u32 + body.len() as u32).to_le_bytes());
        out.extend(header);
        out.extend(body);
        out
    }

    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_le_bytes()).collect()
    }

    /// Builds a binary manifest the way aapt does, with only a root element.
    pub fn binary_manifest(package: &str, split: Option<&str>, utf8: bool) -> Vec<u8> {
        let strings = ["manifest", "package", package, "split", split.unwrap_or("")];
        let (mut offsets, mut text) = (Vec::new(), Vec::new());
        for s in strings {
            offsets.push(text.len() as u32);
            if utf8 {
                text.extend([s.len() as u8, s.len() as u8]);
                text.extend(s.as_bytes());
                text.push(0);
            } else {
                text.extend((s.len() as u16).to_le_bytes());
                text.extend(s.encode_utf16().flat_map(u16::to_le_bytes));
                text.extend([0, 0]);
            }
        }
        let flags = if utf8 { UTF8 } else { 0 };
        let header = words(&[5, 0, flags, 28 + 20, 0]);
        let mut body = words(&offsets);
        body.extend(text);
        let pool = chunk(STRING_POOL, &header, &body);

        let mut attributes = words(&[NONE, 1, 2, 0x0300_0008, 2]);
        if split.is_some() {
            attributes.extend(words(&[NONE, 3, 4, 0x0300_0008, 4]));
        }
        let mut element = words(&[NONE, 0]);
        for value in [20u16, 20, attributes.len() as u16 / 20, 0, 0, 0] {
            element.extend(value.to_le_bytes());
        }
        element.extend(attributes);
        let start = chunk(START_ELEMENT, &words(&[1, NONE]), &element);
        chunk(XML, &[], &[pool, start].concat())
    }

    #[test]
    fn package_and_split_are_read_in_both_encodings() {
        for utf8 in [true, false] {
            let base = identity(&binary_manifest("com.example.game", None, utf8)).unwrap();
            assert_eq!(base.package, "com.example.game");
            assert_eq!(base.split, None);
            let split = identity(&binary_manifest("a.b", Some("config.arm64_v8a"), utf8)).unwrap();
            assert_eq!(split.split.as_deref(), Some("config.arm64_v8a"));
        }
    }

    #[test]
    fn a_damaged_manifest_never_panics() {
        let good = binary_manifest("com.example.game", None, true);
        for length in 0..good.len() {
            identity(&good[..length]);
        }
        for at in 0..good.len() {
            for value in [0, 0x7f, 0xff] {
                let mut bad = good.clone();
                bad[at] = value;
                identity(&bad);
            }
        }
        assert_eq!(identity(b"<manifest package=\"a.b\"/>"), None);
    }
}
