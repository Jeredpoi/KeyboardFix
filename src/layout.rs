//! Соответствие клавиш QWERTY и ЙЦУКЕН.

const EN: &str = "`1234567890-=qwertyuiop[]asdfghjkl;'\\zxcvbnm,./~!@#$%^&*()_+QWERTYUIOP{}ASDFGHJKL:\"|ZXCVBNM<>?";
const RU: &str = "ё1234567890-=йцукенгшщзхъфывапролджэ\\ячсмитьбю.Ё!\"№;%:?*()_+ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭ/ЯЧСМИТЬБЮ,";
/// Число клавиш в одном регистре.
const KEYS: usize = 47;

/// Тот же символ, набранный теми же клавишами в другой раскладке.
pub fn swap(c: char, from_ru: bool) -> char {
    let (from, to) = if from_ru { (RU, EN) } else { (EN, RU) };
    from.chars().position(|x| x == c).and_then(|i| to.chars().nth(i)).unwrap_or(c)
}

/// Символ по скан-коду клавиши.
pub fn from_scan(scan: u32, shift: bool, caps: bool, ru: bool) -> Option<char> {
    let i = match scan {
        0x29 => 0,
        0x02..=0x0D => scan - 0x02 + 1,
        0x10..=0x1B => scan - 0x10 + 13,
        0x1E..=0x28 => scan - 0x1E + 25,
        0x2B => 36,
        0x2C..=0x35 => scan - 0x2C + 37,
        _ => return None,
    } as usize;
    let table = if ru { RU } else { EN };
    let low = table.chars().nth(i)?;
    let upper = if low.is_alphabetic() { shift != caps } else { shift };
    if upper { table.chars().nth(i + KEYS) } else { Some(low) }
}

/// Обычное ли расположение букв: в Dvorak, AZERTY и прочих клавиша `vk` стоит не там.
pub fn is_standard(scan: u32, vk: u16) -> bool {
    from_scan(scan, true, false, false).is_none_or(|c| !c.is_alphabetic() || c as u32 == u32::from(vk))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_layouts() {
        assert!(is_standard(0x10, b'Q'.into()));
        assert!(is_standard(0x33, 0xBC));
        assert!(!is_standard(0x10, 0xDE)); // Dvorak: ' на месте q
        assert!(!is_standard(0x10, b'A'.into())); // AZERTY
    }

    #[test]
    fn tables_align() {
        assert_eq!(EN.chars().count(), KEYS * 2);
        assert_eq!(RU.chars().count(), KEYS * 2);
        for c in EN.chars() {
            assert_eq!(swap(swap(c, false), true), c);
        }
        assert_eq!("ghbdtn/".chars().map(|c| swap(c, false)).collect::<String>(), "привет.");
    }

    #[test]
    fn scan_codes() {
        assert_eq!(from_scan(0x10, false, false, false), Some('q'));
        assert_eq!(from_scan(0x35, false, false, true), Some('.'));
        assert_eq!(from_scan(0x35, true, false, true), Some(','));
        assert_eq!(from_scan(0x1E, false, true, true), Some('Ф'));
        assert_eq!(from_scan(0x33, false, true, false), Some(','));
        assert_eq!(from_scan(0x2B, true, false, false), Some('|'));
    }
}
