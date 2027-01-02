//! Looking for words in the names of tracks, chapters and files: as much of what `NSRegularExpression` does as these need, and nothing to load for it.
//!
//! It knows letters, `.`, `\d \w \s \W \b \p{L}`, `[…]`, groups with `|`, `? * + {n} {n,m}`, `^ $`, and looking ahead and behind by one letter.

use unicode_normalization::char::is_combining_mark;

pub struct Pattern { root: Node, groups: usize, minds_case: bool }

/// Where it was found, in bytes. The first is all of it, and the others are its groups.
pub struct Found { pub places: Vec<Option<(usize, usize)>> }

impl Found {
    pub fn range(&self) -> (usize, usize) { self.places[0].unwrap_or_default() }
    pub fn group<'a>(&self, number: usize, text: &'a str) -> Option<&'a str> {
        self.places.get(number).copied().flatten().and_then(|(from, to)| text.get(from..to))
    }
}

enum Node {
    Letter(char),
    Any,
    Class { is_not: bool, parts: Vec<Part> },
    Begin,
    End,
    Edge,
    /// Without taking anything of the text.
    Ahead { is_not: bool, node: Box<Node> },
    Behind { is_not: bool, node: Box<Node> },
    Group { number: Option<usize>, node: Box<Node> },
    Row(Vec<Node>),
    OneOf(Vec<Node>),
    Times { node: Box<Node>, least: usize, most: usize },
}

enum Part { Range(char, char), Letter, Digit, Word, Space, NoWord }

fn is_digit(letter: char) -> bool {
    letter.is_ascii_digit() || (!letter.is_ascii() && letter.is_numeric() && !letter.is_alphabetic() && !"²³¹¼½¾".contains(letter))
}
fn is_word(letter: char) -> bool { letter.is_alphabetic() || is_digit(letter) || letter == '_' || is_combining_mark(letter) }

/// The small one of a letter that has one.
fn small(letter: char) -> char {
    if letter.is_ascii() { return letter.to_ascii_lowercase() }
    let mut all = letter.to_lowercase();
    match (all.next(), all.next()) { (Some(one), None) => one, _ => letter }
}

fn large(letter: char) -> char {
    let mut all = letter.to_uppercase();
    match (all.next(), all.next()) { (Some(one), None) => one, _ => letter }
}

impl Part {
    fn has(&self, letter: char) -> bool {
        match self {
            Part::Range(from, to) => (*from..=*to).contains(&letter),
            Part::Letter => letter.is_alphabetic() && !is_combining_mark(letter),
            Part::Digit => is_digit(letter),
            Part::Word => is_word(letter),
            Part::NoWord => !is_word(letter),
            Part::Space => letter.is_whitespace(),
        }
    }
}

struct Reader<'a> { text: std::iter::Peekable<std::str::Chars<'a>>, groups: usize }

impl Reader<'_> {
    fn takes(&mut self, letter: char) -> bool { let is = self.text.peek() == Some(&letter); if is { self.text.next(); } is }

    fn one_of(&mut self) -> Node {
        let mut all = vec![self.row()];
        while self.takes('|') { all.push(self.row()) }
        if all.len() == 1 { all.pop().unwrap_or(Node::Row(vec![])) } else { Node::OneOf(all) }
    }

    fn row(&mut self) -> Node {
        let mut row = Vec::new();
        while let Some(next) = self.text.peek().copied() {
            if next == '|' || next == ')' { break }
            self.text.next();
            let one = self.one(next);
            row.push(self.times(one));
        }
        Node::Row(row)
    }

    fn one(&mut self, letter: char) -> Node {
        match letter {
            '.' => Node::Any,
            '^' => Node::Begin,
            '$' => Node::End,
            '(' => self.group(),
            '[' => self.class(),
            '\\' => match self.text.next().unwrap_or('\\') {
                'b' => Node::Edge,
                other => match self.named(other) { Some(part) => Node::Class { is_not: false, parts: vec![part] }, None => Node::Letter(other) },
            },
            other => Node::Letter(other),
        }
    }

    fn named(&mut self, letter: char) -> Option<Part> {
        Some(match letter {
            'd' => Part::Digit,
            'w' => Part::Word,
            'W' => Part::NoWord,
            's' => Part::Space,
            'p' => { for _ in 0..3 { self.text.next(); } Part::Letter }
            _ => return None,
        })
    }

    fn group(&mut self) -> Node {
        let mut number = None;
        let node = if self.takes('?') {
            let behind = self.takes('<');
            match self.text.next() {
                Some(':') => self.one_of(),
                sign => {
                    let (is_not, node) = (sign == Some('!'), Box::new(self.one_of()));
                    if behind { Node::Behind { is_not, node } } else { Node::Ahead { is_not, node } }
                }
            }
        } else {
            self.groups += 1;
            number = Some(self.groups);
            self.one_of()
        };
        self.takes(')');
        if number.is_none() { return node }
        Node::Group { number, node: Box::new(node) }
    }

    fn class(&mut self) -> Node {
        let (is_not, mut parts) = (self.takes('^'), Vec::new());
        while let Some(next) = self.text.next().filter(|next| *next != ']') {
            let from = if next == '\\' {
                let other = self.text.next().unwrap_or('\\');
                if let Some(part) = self.named(other) { parts.push(part); continue }
                other
            } else { next };
            let mut after = self.text.clone();
            if after.next() == Some('-') && let Some(to) = after.next().filter(|to| *to != ']') {
                self.text = after;
                parts.push(Part::Range(from, to));
            } else { parts.push(Part::Range(from, from)) }
        }
        Node::Class { is_not, parts }
    }

    fn times(&mut self, node: Node) -> Node {
        let (least, most) = match self.text.peek() {
            Some('?') => (0, 1),
            Some('*') => (0, usize::MAX),
            Some('+') => (1, usize::MAX),
            Some('{') => {
                let words: String = self.text.by_ref().skip(1).take_while(|letter| *letter != '}').collect();
                let number = |text: &str| text.parse().unwrap_or(usize::MAX);
                let (least, most) = words.split_once(',').map_or_else(|| (number(&words), number(&words)), |(least, most)| (number(least), number(most)));
                return Node::Times { node: Box::new(node), least, most };
            }
            _ => return node,
        };
        self.text.next();
        Node::Times { node: Box::new(node), least, most }
    }
}

struct Search<'a> { text: &'a [(usize, char)], minds_case: bool, places: Vec<Option<(usize, usize)>> }

type Then<'a, 'b> = &'a mut dyn FnMut(&mut Search<'b>, usize) -> bool;

impl<'b> Search<'b> {
    fn letter(&self, at: usize) -> Option<char> { self.text.get(at).map(|(_, letter)| *letter) }

    fn is_edge(&self, at: usize) -> bool {
        let before = at > 0 && self.letter(at - 1).is_some_and(is_word);
        before != self.letter(at).is_some_and(is_word)
    }

    fn has(&self, node: &Node, letter: char) -> bool {
        match node {
            Node::Any => letter != '\n',
            Node::Letter(wanted) => letter == *wanted || !self.minds_case && small(letter) == small(*wanted),
            Node::Class { is_not, parts } => {
                let has = |letter: char| parts.iter().any(|part| part.has(letter));
                *is_not != (has(letter) || !self.minds_case && (has(small(letter)) || has(large(letter))))
            }
            _ => false,
        }
    }

    /// Goes on with `then` from every place that the node can end at, the longest first, until that is content.
    fn go(&mut self, node: &Node, at: usize, then: Then<'_, 'b>) -> bool {
        match node {
            Node::Letter(_) | Node::Any | Node::Class { .. } => self.letter(at).is_some_and(|letter| self.has(node, letter)) && then(self, at + 1),
            Node::Begin => at == 0 && then(self, at),
            Node::End => at == self.text.len() && then(self, at),
            Node::Edge => self.is_edge(at) && then(self, at),
            Node::Ahead { is_not, node } => self.go(node, at, &mut |_, _| true) != *is_not && then(self, at),
            Node::Behind { is_not, node } => (at > 0 && self.go(node, at - 1, &mut |_, end| end == at)) != *is_not && then(self, at),
            Node::Group { number, node } => {
                let number = number.unwrap_or(0);
                let before = self.places[number];
                let is = self.go(node, at, &mut |search, end| {
                    let inside = search.places[number].replace((at, end));
                    then(search, end) || { search.places[number] = inside; false }
                });
                if !is { self.places[number] = before }
                is
            }
            Node::Row(row) => self.row(row, at, then),
            Node::OneOf(all) => all.iter().any(|one| self.go(one, at, then)),
            Node::Times { node, least, most } => self.times(node, *least, *most, at, then),
        }
    }

    fn row(&mut self, row: &[Node], at: usize, then: Then<'_, 'b>) -> bool {
        let Some((first, rest)) = row.split_first() else { return then(self, at) };
        if rest.is_empty() { return self.go(first, at, then) }
        self.go(first, at, &mut |search, next| search.row(rest, next, then))
    }

    fn times(&mut self, node: &Node, least: usize, most: usize, at: usize, then: Then<'_, 'b>) -> bool {
        if matches!(node, Node::Letter(_) | Node::Any | Node::Class { .. }) {
            // One letter after the other, without a step of its own for each.
            let mut end = at;
            while end - at < most && self.letter(end).is_some_and(|letter| self.has(node, letter)) { end += 1 }
            while end >= at + least {
                if then(self, end) { return true }
                if end == at { break }
                end -= 1;
            }
            return false;
        }
        let (fewer, rest) = (least.saturating_sub(1), most.saturating_sub(1));
        if most > 0 && self.go(node, at, &mut |search, next| next > at && search.times(node, fewer, rest, next, then)) { return true }
        least == 0 && then(self, at)
    }
}

impl Pattern {
    /// Capitals make no difference.
    pub fn new(text: &str) -> Pattern { Pattern::read(text, false) }
    pub fn exact(text: &str) -> Pattern { Pattern::read(text, true) }

    fn read(text: &str, minds_case: bool) -> Pattern {
        let mut reader = Reader { text: text.chars().peekable(), groups: 0 };
        let root = reader.one_of();
        Pattern { root, groups: reader.groups, minds_case }
    }

    pub fn is_in(&self, text: &str) -> bool { self.find(text).is_some() }

    /// The first place that fits.
    pub fn find(&self, text: &str) -> Option<Found> {
        let letters: Vec<(usize, char)> = text.char_indices().collect();
        let mut search = Search { text: &letters, minds_case: self.minds_case, places: vec![None; self.groups + 1] };
        let byte = |place: usize| letters.get(place).map_or(text.len(), |(byte, _)| *byte);
        for start in 0..=letters.len() {
            let mut end = start;
            if search.go(&self.root, start, &mut |_, at| { end = at; true }) {
                let mut places: Vec<_> = search.places.iter().map(|place| place.map(|(from, to)| (byte(from), byte(to)))).collect();
                places[0] = Some((byte(start), byte(end)));
                return Some(Found { places });
            }
            search.places.fill(None);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(pattern: &str, text: &'a str) -> Option<&'a str> {
        Pattern::new(pattern).find(text).map(|found| { let (from, to) = found.range(); &text[from..to] })
    }

    #[test]
    fn finds_what_the_swift_app_finds() {
        assert_eq!(found(r"\bsigns?\b|\bsongs?\b", "Only SIGNS here"), Some("SIGNS"));
        assert_eq!(found(r"\bsigns?\b", "designs"), None);
        assert_eq!(found(r"(?<![\p{L}\d])ed[ ._-]*\d*(?![\p{L}\d])", "red ED 2"), Some("ED 2"));
        assert_eq!(found(r"\bdirector(?!['’]?s?\s+(cut|edition))", "Director's Cut"), None);
        assert_eq!(found(r"a(b|c)*d", "xabcbd"), Some("abcbd"));
        assert_eq!(found(r"^\W*[\W\d]*$", " - 04"), Some(" - 04"));
        assert_eq!(found(r"x{2,3}", "axxxx"), Some("xxx"));
        assert_eq!(found(r"[^\]]+", "]ab]"), Some("ab"));
        assert_eq!(found(r"начальные[ _-]*титры", "НАЧАЛЬНЫЕ ТИТРЫ"), Some("НАЧАЛЬНЫЕ ТИТРЫ"));
        assert!(Pattern::exact(r"\bHI\b").is_in("a HI") && !Pattern::exact(r"\bHI\b").is_in("Hi there"));
    }

    #[test]
    fn tells_what_its_groups_found() {
        let text = "é S01E12 x";
        let found = Pattern::new(r"s(\d{1,2})(x)?e(\d+)").find(text).unwrap();
        assert_eq!((found.group(1, text), found.group(2, text), found.group(3, text)), (Some("01"), None, Some("12")));
        assert_eq!(found.range(), (3, 9));
    }
}
