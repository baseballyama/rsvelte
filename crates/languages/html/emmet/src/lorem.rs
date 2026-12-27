//! Filler text, such as `lorem`, `lorem10` and `loremru5-10`.

use rsvelte_kernel::source::packed::Text;

use crate::vendor::data;

/// How many words a text has at most.
const MOST_WORDS: usize = 10_000;

/// The numbers filler text is made with: the same seed gives the same text.
#[derive(Clone, Debug)]
pub struct Random(u32);

impl Random {
    #[must_use]
    pub const fn new(seed: u32) -> Self {
        Self(seed)
    }

    /// The next number of mulberry32, as the oracle computes it.
    const fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x6D2B_79F5);
        let mut mixed = (self.0 ^ (self.0 >> 15)).wrapping_mul(1 | self.0);
        mixed ^= mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(0x3D | mixed));
        mixed ^ (mixed >> 14)
    }

    /// A number from `from` up to, but not, `to`; `from` where they are equal.
    const fn between(&mut self, from: usize, to: usize) -> usize {
        let share = self.next() as u64 * (to - from) as u64;
        from + (share >> 32) as usize
    }
}

/// How much filler text an element's name asks for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Filler {
    common: &'static [Text],
    words: &'static [Text],
    least: usize,
    most: usize,
}

impl Filler {
    /// Reads `lorem`, a language, a number of words and `-` with the most words.
    pub(crate) fn named(name: &str) -> Option<Self> {
        let start = name.get(..5)?;
        if !start.eq_ignore_ascii_case("lorem") {
            return None;
        }
        let rest = &name[5..];
        let digits = rest.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let (common, words) = match &rest[..rest.len() - digits.len()] {
            "ru" => (data::RUSSIAN_COMMON, data::RUSSIAN_WORDS),
            "sp" => (data::SPANISH_COMMON, data::SPANISH_WORDS),
            _ => (data::LATIN_COMMON, data::LATIN_WORDS),
        };
        let (least, most) = match digits.split_once('-') {
            Some((least, most)) => (least, Some(most)),
            None => (digits, None),
        };
        let is_number = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        if !is_number(least) || !most.is_none_or(is_number) {
            return None;
        }
        let least = words_of(least).map_or(30, |words| words.max(1));
        let most = most.and_then(words_of).unwrap_or(least).max(least);
        Some(Self {
            common,
            words,
            least,
            most,
        })
    }

    /// The text, which starts with the usual words where it is the `first` of its repetitions.
    pub(crate) fn text(self, first: bool, random: &mut Random) -> String {
        let count = random.between(self.least, self.most);
        let mut sentences = Vec::new();
        let mut written = 0;
        if first {
            let words = &self.common[..count.min(self.common.len())];
            written = words.len();
            sentences.push(sentence(data::STRINGS.iter(words), Some('.'), random));
        }
        while written < count {
            let length = random.between(2, 30).min(count - written);
            let mut words: Vec<&str> = Vec::new();
            while words.len() < length {
                let word = data::STRINGS.get(self.words[random.between(0, self.words.len())]);
                if !words.contains(&word) {
                    words.push(word);
                }
            }
            written += length;
            sentences.push(sentence(words.iter().copied(), None, random));
        }
        sentences.join(" ")
    }
}

/// `digits` as a number of words; `None` where there are none.
fn words_of(digits: &str) -> Option<usize> {
    (!digits.is_empty()).then(|| digits.parse().unwrap_or(MOST_WORDS).min(MOST_WORDS))
}

/// `words` with commas after some of them, a capital first and `end` or one of the usual ends last.
fn sentence<'w>(
    words: impl ExactSizeIterator<Item = &'w str>,
    end: Option<char>,
    random: &mut Random,
) -> String {
    let mut commas = vec![false; words.len()];
    if words.len() > 1 {
        let count = match words.len() {
            4..=6 => random.between(0, 1),
            7..=12 => random.between(0, 2),
            _ => random.between(1, 4),
        };
        for _ in 0..count {
            commas[random.between(0, words.len() - 2)] = true;
        }
    }
    let mut out = String::new();
    for (index, (word, comma)) in words.zip(commas).enumerate() {
        if index == 0 {
            let mut letters = word.chars();
            out.extend(letters.next().into_iter().flat_map(char::to_uppercase));
            out.push_str(letters.as_str());
        } else {
            out.push(' ');
            out.push_str(word);
        }
        if comma {
            out.push(',');
        }
    }
    // The last of the ends is never chosen.
    out.push(end.unwrap_or_else(|| ['?', '!', '.', '.'][random.between(0, 4)]));
    out
}
