//! From words and their places to the text. The Chinese recognition reads English badly ("loca lhost") and the English
//! one cannot read Chinese, so both look at a picture and each has its say about what it knows.

use crate::ocr::Word;

impl Word {
    fn right(&self) -> f32 {
        self.left + self.width
    }

    fn bottom(&self) -> f32 {
        self.top + self.height
    }

    fn has(&self, kind: fn(char) -> bool) -> bool {
        self.text.chars().any(kind)
    }
}

/// Chinese characters and the like, not their punctuation.
fn character(letter: char) -> bool {
    matches!(letter as u32, 0x3005..=0x3007 | 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xF900..=0xFAFF)
}

/// Signs as wide as a character: the space around them belongs to them.
fn sign(letter: char) -> bool {
    "，。、；：？！“”‘’（）《》〈〉【】「」『』…—·℃％～".contains(letter)
}

fn latin(letter: char) -> bool {
    letter.is_ascii_alphanumeric()
}

struct Row {
    top: f32,
    bottom: f32,
    words: Vec<Word>,
}

impl Row {
    fn height(&self) -> f32 {
        self.bottom - self.top
    }

    /// Whether something with this top and bottom stands beside the row, not above or below.
    fn beside(&self, top: f32, bottom: f32) -> bool {
        let both = self.bottom.min(bottom) - self.top.max(top);
        both > 0.6 * self.height().min(bottom - top)
    }
}

/// Lines that stand beside each other become one.
fn rows(lines: Vec<Vec<Word>>) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for words in lines.into_iter().filter(|words| !words.is_empty()) {
        let top = words.iter().map(|word| word.top).fold(f32::MAX, f32::min);
        let bottom = words.iter().map(Word::bottom).fold(0.0, f32::max);
        match rows.iter_mut().find(|row| row.beside(top, bottom)) {
            Some(row) => row.words.extend(words),
            None => rows.push(Row { top, bottom, words }),
        }
    }
    rows.sort_by(|a, b| a.top.total_cmp(&b.top));
    for row in &mut rows {
        row.words.sort_by(|a, b| a.left.total_cmp(&b.left));
    }
    rows
}

fn letters(text: &str) -> usize {
    text.chars().filter(|&letter| latin(letter)).count()
}

/// A word and whether the English reading found it.
type Piece = (Word, bool);

/// Of the readings of the same words the English one, unless it has lost some of them.
fn chosen(group: Vec<Piece>) -> Vec<Piece> {
    let (english, own): (Vec<_>, Vec<_>) = group.into_iter().partition(|(_, english)| *english);
    let count = |pieces: &[Piece]| {
        pieces
            .iter()
            .map(|(word, _)| letters(&word.text))
            .sum::<usize>()
    };
    let (theirs, ours) = (count(&english), count(&own));
    // What only the English reading saw is often no word at all but a part of an icon.
    let seen = if own.is_empty() {
        theirs > 1
    } else {
        !english.is_empty()
    };
    if seen && theirs * 10 >= ours * 7 {
        english
    } else {
        own
    }
}

/// A part of a row in both readings, with the English words between two places of the row.
fn better(row: &Row, part: &[Word], english: &[Word], from: f32, to: f32) -> Vec<Piece> {
    let slack = 0.15 * row.height();
    let inside = |word: &&Word| {
        let middle = word.left + word.width / 2.0;
        (from..to).contains(&middle) && word.left > from - slack && word.right() < to + slack
    };
    let theirs = english
        .iter()
        .filter(|word| row.beside(word.top, word.bottom()))
        .filter(inside);
    let mut all: Vec<Piece> = part.iter().map(|word| (word.clone(), false)).collect();
    all.extend(theirs.map(|word| (word.clone(), true)));
    all.sort_by(|a, b| a.0.left.total_cmp(&b.0.left));
    let mut pieces = Vec::new();
    let mut group: Vec<Piece> = Vec::new();
    let mut end = 0.0;
    for piece in all {
        if let Some((first, _)) = group.first() {
            // Words that only touch are not the same.
            if piece.0.left > end - 0.25 * piece.0.width.min(end - first.left) {
                pieces.extend(chosen(std::mem::take(&mut group)));
                end = 0.0;
            }
        }
        end = piece.0.right().max(end);
        group.push(piece);
    }
    pieces.extend(chosen(group));
    pieces
}

/// Takes the Chinese signs away that the English reading has added to the ends of its words as its own.
fn trimmed(pieces: &mut [Piece], before: usize, after: usize) {
    if let Some((word, true)) = pieces.first_mut() {
        for _ in 0..before {
            if word.text.starts_with(['(', '"', '\'', '<', '[']) {
                word.text.remove(0);
            }
        }
    }
    if let Some((word, true)) = pieces.last_mut() {
        for _ in 0..after {
            if word
                .text
                .ends_with([',', '.', ';', ':', '!', '?', ')', '"', '\'', '>', ']'])
            {
                word.text.pop();
            }
        }
    }
}

/// Each part of a row from the reading that knows it.
fn merged(row: &Row, english: &[Word]) -> Vec<Piece> {
    let words = &row.words;
    if !words.iter().any(|word| word.has(character)) {
        return better(row, words, english, f32::MIN, f32::MAX);
    }
    // Signs that the English reading may have added to a word beside them.
    let open = |word: &&Word| {
        word.text
            .chars()
            .all(|letter| sign(letter) && !"℃％·".contains(letter))
    };
    let mut pieces = Vec::new();
    let mut start = 0;
    while start < words.len() {
        // From one word with letters to the last before the next Chinese character.
        let rest = &words[start..];
        let end = rest
            .iter()
            .position(|word| word.has(character) || word.text == "℃");
        let end = rest[..end.unwrap_or(rest.len())]
            .iter()
            .rposition(|word| word.has(latin));
        let Some(end) = end.filter(|_| words[start].has(latin)) else {
            pieces.push((words[start].clone(), false));
            start += 1;
            continue;
        };
        let end = start + end + 1;
        let before = words[..start].iter().rev().take_while(open).count();
        let after = words[end..].iter().take_while(open).count();
        let from = start
            .checked_sub(before + 1)
            .map_or(f32::MIN, |index| words[index].right());
        let to = words.get(end + after).map_or(f32::MAX, |word| word.left);
        let mut part = better(row, &words[start..end], english, from, to);
        trimmed(&mut part, before, after);
        pieces.extend(part);
        start = end;
    }
    pieces
}

/// How wide the letters from ! to ~ usually are, in hundredths of their height.
const WIDTHS: [u8; 94] = [
    30, 42, 56, 56, 88, 70, 24, 34, 34, 46, 56, 28, 35, 28, 39, 56, 56, 56, 56, 56, 56, 56, 56, 56,
    56, 28, 28, 56, 56, 56, 46, 94, 62, 64, 63, 69, 58, 55, 69, 72, 28, 50, 63, 54, 82, 72, 74, 62,
    74, 63, 59, 59, 71, 59, 89, 58, 55, 58, 34, 39, 34, 56, 55, 60, 55, 61, 51, 61, 55, 32, 56, 60,
    27, 27, 54, 28, 91, 60, 60, 61, 61, 38, 46, 37, 60, 53, 80, 51, 53, 48, 34, 27, 34, 56,
];

/// How badly the words of a row fit letters that are all equally wide, as in code, and those of usual text; and how
/// wide each letter would be.
fn fits(pieces: &[Piece]) -> Option<(f32, f32, f32)> {
    let sizes: Vec<(f32, f32, f32)> = pieces
        .iter()
        .map(|(word, _)| word)
        .filter(|word| {
            word.text.len() > 2 && word.text.bytes().all(|letter| letter.is_ascii_graphic())
        })
        .map(|word| {
            let usual = word
                .text
                .bytes()
                .map(|letter| WIDTHS[letter as usize - 33] as f32);
            (
                word.width,
                word.text.len() as f32 - 0.2,
                usual.sum::<f32>() / 100.0 - 0.1,
            )
        })
        .collect();
    if sizes.len() < 2 {
        return None;
    }
    let wide: f32 = sizes.iter().map(|size| size.0).sum();
    let badly = |of: fn(&(f32, f32, f32)) -> f32| {
        let each = wide / sizes.iter().map(of).sum::<f32>();
        let away = sizes
            .iter()
            .map(|size| (size.0 / (of(size) * each) - 1.0).abs())
            .sum::<f32>();
        (away / sizes.len() as f32, each)
    };
    let (even, each) = badly(|size| size.1);
    Some((even, badly(|size| size.2).0, each))
}

/// How much better words fit one kind of letters than the other before it counts.
const CLEAR: f32 = 0.03;

fn joined(row: &Row, pieces: &[Piece], code: bool) -> String {
    // Code has much room around a point; a space there is as wide as every letter.
    let even = match fits(pieces) {
        Some((even, usual, each)) if code || even + CLEAR < usual => {
            (even < usual + CLEAR).then_some(0.7 * each)
        }
        None if code => Some(0.4 * row.height()),
        _ => None,
    };
    let mut text = String::new();
    let mut before: Option<&Piece> = None;
    for piece in pieces {
        let (word, english) = piece;
        if let Some((before, both)) = before {
            let gap = word.left - before.right();
            let last = before.text.chars().last().unwrap_or(' ');
            let next = word.text.chars().next().unwrap_or(' ');
            let chinese = (character(last), character(next));
            let space = if chinese == (true, true) || sign(last) || sign(next) {
                f32::MAX
            } else if let Some(even) = even {
                even
            } else if chinese != (false, false) {
                0.2 * row.height()
            } else if *both && *english && last.is_alphanumeric() && next.is_alphanumeric() {
                f32::MIN
            } else {
                0.15 * row.height()
            };
            if gap > 2.0 * row.height() {
                text.push('\t');
            } else if gap > space {
                text.push(' ');
            }
        }
        text += &word.text;
        before = Some(piece);
    }
    text
}

/// What the recognitions are known to take for something else.
fn corrected(text: &str) -> String {
    let letters: Vec<char> = text.chars().collect();
    let mut result: Vec<char> = Vec::with_capacity(letters.len());
    for (index, &letter) in letters.iter().enumerate() {
        let before = result.last().copied().unwrap_or(' ');
        let after = letters.get(index + 1).copied().unwrap_or(' ');
        let inside = |kind: fn(char) -> bool| kind(before) && kind(after);
        let chinese = character(before) || character(after) || sign(before) || sign(after);
        let half = |letter: char| char::from_u32(letter as u32 - 0xFEE0).unwrap_or(letter);
        result.push(match letter {
            // A nought with a stroke, as code fonts have it.
            'Ø' | 'ø' => '0',
            'l' if capital(before, &letters[index + 1..]) => 'I',
            // 0xFF
            'O' | 'o' | 'e' if after == 'x' && !before.is_alphanumeric() => {
                let rest = &letters[index + 2..];
                let end = rest
                    .iter()
                    .position(|letter| !letter.is_ascii_alphanumeric());
                let digits = &rest[..end.unwrap_or(rest.len())];
                let hex = |digit: &char| digit.is_ascii_hexdigit() && !digit.is_lowercase();
                if digits.len() > 1 && digits.iter().all(hex) {
                    '0'
                } else {
                    letter
                }
            }
            '一' | '—' if inside(latin) => '-',
            '•' | '·' if inside(latin) => '.',
            '，' | '！' | '（' | '）' | '：' | '；' | '？' if chinese && !inside(latin) => {
                letter
            }
            '\u{FF01}'..='\u{FF5E}' if letter != '～' => half(letter),
            _ => letter,
        });
    }
    numbers(&result)
}

/// Whether an l is a capital I, which looks the same in many fonts: no word begins with ln, lll or a small letter before
/// capitals, and within a name such as savedInstanceState a few words are likely.
fn capital(before: char, rest: &[char]) -> bool {
    let word: String = rest
        .iter()
        .take_while(|letter| letter.is_ascii_alphabetic())
        .collect();
    if before.is_ascii_lowercase() {
        let likely = [
            "nstance", "nfo", "nput", "nt", "ndex", "nit", "nner", "nflat", "nval", "nsert",
            "nclude",
        ];
        return likely.iter().any(|start| word.starts_with(start));
    }
    let mut next = word.chars();
    let (first, second) = (next.next(), next.next());
    let large = |letter: Option<char>| letter.is_some_and(|letter| letter.is_ascii_uppercase());
    (first == Some('n') && second.is_some())
        || word.starts_with("ll")
        || (large(first) && second.is_none_or(|letter| letter.is_ascii_uppercase()))
}

/// In a number such as 127.0.0.l there are no letters.
fn numbers(letters: &[char]) -> String {
    let within = |letter: &char| letter.is_ascii_graphic();
    let mut text = String::new();
    for part in letters.chunk_by(|a, b| within(a) == within(b)) {
        let digits = part.iter().filter(|letter| letter.is_ascii_digit()).count();
        let other = |letter: &&char| letter.is_ascii_alphabetic() && !"lIOo".contains(**letter);
        let number = digits > 2 && !part.iter().any(|letter| other(&letter));
        text.extend(part.iter().map(|&letter| match letter {
            'l' | 'I' if number => '1',
            'O' | 'o' if number => '0',
            _ => letter,
        }));
    }
    text
}

pub fn text(chinese: Vec<Vec<Word>>, english: Vec<Vec<Word>>) -> String {
    if chinese.is_empty() {
        return text_of(rows(english), &[]);
    }
    let english: Vec<Word> = english.into_iter().flatten().collect();
    text_of(rows(chinese), &english)
}

fn text_of(rows: Vec<Row>, english: &[Word]) -> String {
    let rows: Vec<_> = rows.iter().map(|row| (row, merged(row, english))).collect();
    // A row of one word does not tell; it is most likely like the others.
    let all = rows.iter().filter_map(|(_, pieces)| fits(pieces));
    let sum = all.fold((0.0, 0.0), |sum, fit| (sum.0 + fit.0, sum.1 + fit.1));
    let lines = rows
        .iter()
        .map(|(row, pieces)| corrected(&joined(row, pieces, sum.0 + CLEAR < sum.1)));
    lines.collect::<Vec<_>>().join("\n").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words with a letter of 10 points and the places they begin at.
    fn line(top: f32, words: &[(&str, f32)]) -> Vec<Word> {
        let word = |&(text, left): &(&str, f32)| Word {
            text: text.into(),
            left,
            top,
            width: 10.0 * text.chars().count() as f32 - 1.0,
            height: 20.0,
        };
        words.iter().map(word).collect()
    }

    #[test]
    fn each_reading_is_taken_for_what_it_knows() {
        let chinese = vec![
            line(
                0.0,
                &[
                    ("打", 0.0),
                    ("开", 10.0),
                    ("And", 28.0),
                    ("roid", 60.0),
                    ("Studio", 108.0),
                    ("，", 169.0),
                    ("再", 186.0),
                    ("点", 196.0),
                ],
            ),
            line(40.0, &[("loca", 0.0), ("lhost", 42.0)]),
        ];
        let english = vec![
            line(
                0.0,
                &[
                    ("fTF", 0.0),
                    ("Android", 28.0),
                    ("Studio,", 108.0),
                    ("\"A\"", 186.0),
                ],
            ),
            line(40.0, &[("localhost", 0.0)]),
        ];
        assert_eq!(
            text(chinese, english),
            "打开 Android Studio，再点\nlocalhost"
        );
    }

    #[test]
    fn what_one_reading_lost_comes_from_the_other() {
        let chinese = vec![line(
            0.0,
            &[("2o26", 0.0), ("一", 40.0), ("l2", 50.0), ("15：59", 90.0)],
        )];
        let english = vec![line(0.0, &[("2026-12", 0.0)])];
        assert_eq!(text(chinese, english), "2026-12 15:59");
        // Without any Chinese there is one reading only.
        assert_eq!(
            text(vec![], vec![line(0.0, &[("no", 0.0), ("Chinese", 30.0)])]),
            "no Chinese"
        );
        assert_eq!(
            text(vec![line(0.0, &[("没", 0.0), ("有", 10.0)])], vec![]),
            "没有"
        );
        assert_eq!(text(vec![], vec![]), "");
    }

    #[test]
    fn rows_are_put_together_from_the_left_and_from_the_top() {
        let chinese = vec![
            line(40.0, &[("下", 0.0)]),
            line(2.0, &[("值", 200.0)]),
            line(0.0, &[("名", 0.0), ("称", 10.0)]),
        ];
        assert_eq!(text(chinese, vec![]), "名称\t值\n下");
    }

    #[test]
    fn in_code_there_are_no_spaces_around_a_point() {
        // The letters are 10 points wide each, so a gap of 4 is only what a point leaves free.
        let words = line(
            0.0,
            &[("lang.", 0.0), ("Object", 54.0), ("clone();", 124.0)],
        );
        assert_eq!(
            text(vec![words.clone()], vec![words]),
            "lang.Object clone();"
        );
    }

    #[test]
    fn known_mistakes_are_put_right() {
        for (read, right) in [
            ("Color(OxFFFF6B35)", "Color(0xFFFF6B35)"),
            ("Color(exFFFF6B35)", "Color(0xFFFF6B35)"),
            ("exceed oxygen Ox", "exceed oxygen Ox"),
            ("127.ø.0.l", "127.0.0.1"),
            ("l0 items, 2nd", "l0 items, 2nd"),
            ("savedlnstanceState toInt", "savedInstanceState toInt"),
            (
                "java.lang.lllegalStateException",
                "java.lang.IllegalStateException",
            ),
            ("java.io.lOException", "java.io.IOException"),
            (
                "lParam walnut line all illness",
                "lParam walnut line all illness",
            ),
            ("ln -s", "ln -s"),
            ("app_name （第 1 行）", "app_name （第 1 行）"),
            ("23．5℃，60％", "23.5℃，60%"),
            ("15：59", "15:59"),
            ("错误：找不到", "错误：找不到"),
            ("列奥纳多·达芬奇", "列奥纳多·达芬奇"),
        ] {
            assert_eq!(corrected(read), right);
        }
    }
}
