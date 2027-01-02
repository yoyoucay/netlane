//! Packs pictures and sound the way RTMP carries them.

/// Pictures come from encoders as units with a start code between them.
fn units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut at = 0;
    while at + 3 <= data.len() {
        if data[at..at + 3] == [0, 0, 1] {
            starts.push(at + 3);
            at += 3;
        } else {
            at += 1;
        }
    }
    let ends = starts
        .iter()
        .skip(1)
        .map(|start| start - 3)
        .chain([data.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&start, end)| {
            let mut unit = &data[start..end];
            // A start code can have one more zero, which belongs to neither unit.
            while let [rest @ .., 0] = unit {
                unit = rest;
            }
            unit
        })
        .filter(|unit| !unit.is_empty())
        .collect()
}

const KEY_PICTURE: u8 = 5;
const SEQUENCE: u8 = 7;
const PICTURE_SET: u8 = 8;
const DELIMITER: u8 = 9;

fn kind(unit: &[u8]) -> u8 {
    unit[0] & 0x1f
}

pub fn is_key_picture(data: &[u8]) -> bool {
    units(data).iter().any(|unit| kind(unit) == KEY_PICTURE)
}

/// What a player needs before the first picture. `None` if the data does not have it.
pub fn video_header(data: &[u8]) -> Option<Vec<u8>> {
    let units = units(data);
    let find = |wanted| units.iter().find(|unit| kind(unit) == wanted).copied();
    let (sequence, pictures) = (find(SEQUENCE)?, find(PICTURE_SET)?);
    let (profile, limits, level) = (*sequence.get(1)?, *sequence.get(2)?, *sequence.get(3)?);
    // Key picture, H.264, header, no shift of time. Then version 1 and lengths of four bytes.
    let mut body = vec![0x17, 0, 0, 0, 0, 1, profile, limits, level, 0xff, 0xe1];
    for (index, unit) in [sequence, pictures].into_iter().enumerate() {
        if index == 1 {
            body.push(1);
        }
        body.extend(u16::try_from(unit.len()).ok()?.to_be_bytes());
        body.extend(unit);
    }
    Some(body)
}

/// One picture. The headers inside are left out, because `video_header` has sent them.
/// `shift` says how much later it is shown than decoded, in milliseconds.
pub fn video(data: &[u8], shift: u32) -> Vec<u8> {
    let first = if is_key_picture(data) { 0x17 } else { 0x27 };
    let mut body = Vec::with_capacity(data.len() + 16);
    body.extend([first, 1]);
    body.extend(&shift.min(0x007f_ffff).to_be_bytes()[1..]);
    for unit in units(data) {
        if matches!(kind(unit), SEQUENCE | PICTURE_SET | DELIMITER) {
            continue;
        }
        body.extend((unit.len() as u32).to_be_bytes());
        body.extend(unit);
    }
    body
}

/// For AAC in stereo with low complexity.
pub fn audio_header(rate: u32) -> Option<Vec<u8>> {
    const RATES: [u32; 4] = [96_000, 88_200, 64_000, 48_000];
    let index = if rate == 44_100 {
        4
    } else {
        RATES.iter().position(|known| *known == rate)? as u16
    };
    // Five bits for the kind, four for the rate, four for the channels.
    let config: u16 = (2 << 11) | (index << 7) | (2 << 3);
    let [high, low] = config.to_be_bytes();
    Some(vec![0xaf, 0, high, low])
}

pub fn audio(data: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(data.len() + 2);
    body.extend([0xaf, 1]);
    body.extend(data);
    body
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PICTURE: [u8; 27] = [
        0, 0, 0, 1, 0x67, 0x64, 0, 0x2a, 9, 0, 0, 0, 1, 0x68, 0xee, 0, 0, 1, 0x65, 1, 2, 3, 0, 0,
        1, 0x65, 7,
    ];

    #[test]
    fn a_key_picture_is_split_into_its_parts() {
        assert!(is_key_picture(&PICTURE));
        let header = video_header(&PICTURE).unwrap();
        assert_eq!(
            header,
            [
                0x17, 0, 0, 0, 0, 1, 0x64, 0, 0x2a, 0xff, 0xe1, 0, 5, 0x67, 0x64, 0, 0x2a, 9, 1, 0,
                2, 0x68, 0xee
            ]
        );
        assert_eq!(
            video(&PICTURE, 258),
            [
                0x17, 1, 0, 1, 2, 0, 0, 0, 4, 0x65, 1, 2, 3, 0, 0, 0, 2, 0x65, 7
            ]
        );
    }

    #[test]
    fn other_pictures_have_no_header() {
        let picture = [0, 0, 1, 0x41, 9, 9];
        assert!(!is_key_picture(&picture));
        assert_eq!(video_header(&picture), None);
        assert_eq!(video(&picture, 0)[..5], [0x27, 1, 0, 0, 0]);
        assert!(units(&[1, 2]).is_empty());
    }

    #[test]
    fn sound_is_described_by_two_bytes() {
        assert_eq!(audio_header(48_000).unwrap(), [0xaf, 0, 0x11, 0x90]);
        assert_eq!(audio_header(44_100).unwrap(), [0xaf, 0, 0x12, 0x10]);
        assert_eq!(audio_header(12_345), None);
    }
}
