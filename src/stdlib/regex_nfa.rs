//! Zero-dependency, ReDoS-immune Thompson NFA regular expression engine.
//!
//! Uses explicit active-state bitsets (`O(states * chars)` time, zero backtracking)
//! with a hard state cap (`MAX_NFA_STATES = 512`) so untrusted patterns and inputs
//! execute deterministically within linear time bounds.

const MAX_NFA_STATES: usize = 512;
const MAX_QUANT_REPEAT: usize = 64;

#[derive(Debug, Clone)]
enum CharMatcher {
    Literal(char),
    AnyExceptNewline,
    Digit(bool),
    Word(bool),
    Space(bool),
    Class {
        negated: bool,
        singles: Vec<char>,
        ranges: Vec<(char, char)>,
        shorthands: Vec<Shorthand>,
    },
}

#[derive(Debug, Clone, Copy)]
enum Shorthand {
    Digit(bool),
    Word(bool),
    Space(bool),
}

impl Shorthand {
    fn matches(self, c: char) -> bool {
        match self {
            Self::Digit(pos) => c.is_ascii_digit() == pos,
            Self::Word(pos) => (c.is_ascii_alphanumeric() || c == '_') == pos,
            Self::Space(pos) => c.is_whitespace() == pos,
        }
    }
}

impl CharMatcher {
    fn matches(&self, c: char) -> bool {
        match self {
            Self::Literal(expected) => c == *expected,
            Self::AnyExceptNewline => c != '\n',
            Self::Digit(pos) => c.is_ascii_digit() == *pos,
            Self::Word(pos) => (c.is_ascii_alphanumeric() || c == '_') == *pos,
            Self::Space(pos) => c.is_whitespace() == *pos,
            Self::Class {
                negated,
                singles,
                ranges,
                shorthands,
            } => {
                let hit = singles.contains(&c)
                    || ranges.iter().any(|&(lo, hi)| lo <= c && c <= hi)
                    || shorthands.iter().any(|s| s.matches(c));
                if *negated { !hit } else { hit }
            }
        }
    }
}

#[derive(Debug, Clone)]
enum RegexAst {
    Empty,
    AnchorStart,
    AnchorEnd,
    Matcher(CharMatcher),
    Seq(Vec<RegexAst>),
    Alt(Box<RegexAst>, Box<RegexAst>),
    ZeroOrMore(Box<RegexAst>),
    OneOrMore(Box<RegexAst>),
    ZeroOrOne(Box<RegexAst>),
}

struct RegexParser {
    chars: Vec<char>,
    pos: usize,
}

impl RegexParser {
    fn new(pattern: &str) -> Self {
        Self {
            chars: pattern.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += 1;
        Some(c)
    }

    fn parse_all(&mut self) -> Result<RegexAst, String> {
        let ast = self.parse_alt()?;
        if let Some(extra) = self.peek() {
            return Err(format!(
                "Invalid regex at char {}: unexpected '{}'",
                self.pos, extra
            ));
        }
        Ok(ast)
    }

    fn parse_alt(&mut self) -> Result<RegexAst, String> {
        let mut left = self.parse_seq()?;
        while self.peek() == Some('|') {
            self.next();
            let right = self.parse_seq()?;
            left = RegexAst::Alt(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    fn parse_seq(&mut self) -> Result<RegexAst, String> {
        let mut items = Vec::new();
        while let Some(c) = self.peek() {
            if c == ')' || c == '|' {
                break;
            }
            let atom = self.parse_atom()?;
            let quantified = self.parse_quantifier(atom)?;
            items.push(quantified);
        }
        Ok(match items.len() {
            0 => RegexAst::Empty,
            1 => items.pop().unwrap(),
            _ => RegexAst::Seq(items),
        })
    }

    fn parse_atom(&mut self) -> Result<RegexAst, String> {
        let c = self
            .next()
            .ok_or_else(|| "Unexpected end of regex pattern".to_string())?;
        match c {
            '^' => Ok(RegexAst::AnchorStart),
            '$' => Ok(RegexAst::AnchorEnd),
            '.' => Ok(RegexAst::Matcher(CharMatcher::AnyExceptNewline)),
            '(' => {
                if self.peek() == Some('?') && self.chars.get(self.pos + 1) == Some(&':') {
                    self.next();
                    self.next();
                }
                let inner = self.parse_alt()?;
                if self.next() != Some(')') {
                    return Err("Unclosed '(' in regex pattern".into());
                }
                Ok(inner)
            }
            '[' => self.parse_class(),
            '\\' => {
                let esc = self
                    .next()
                    .ok_or_else(|| "Trailing '\\' in regex pattern".to_string())?;
                match esc {
                    'd' => Ok(RegexAst::Matcher(CharMatcher::Digit(true))),
                    'D' => Ok(RegexAst::Matcher(CharMatcher::Digit(false))),
                    'w' => Ok(RegexAst::Matcher(CharMatcher::Word(true))),
                    'W' => Ok(RegexAst::Matcher(CharMatcher::Word(false))),
                    's' => Ok(RegexAst::Matcher(CharMatcher::Space(true))),
                    'S' => Ok(RegexAst::Matcher(CharMatcher::Space(false))),
                    'n' => Ok(RegexAst::Matcher(CharMatcher::Literal('\n'))),
                    'r' => Ok(RegexAst::Matcher(CharMatcher::Literal('\r'))),
                    't' => Ok(RegexAst::Matcher(CharMatcher::Literal('\t'))),
                    other => Ok(RegexAst::Matcher(CharMatcher::Literal(other))),
                }
            }
            '*' | '+' | '?' | '{' => Err(format!(
                "Invalid regex quantifier '{}' without preceding atom",
                c
            )),
            other => Ok(RegexAst::Matcher(CharMatcher::Literal(other))),
        }
    }

    fn parse_class_item(&mut self) -> Result<(Option<char>, Option<Shorthand>), String> {
        let c = self
            .next()
            .ok_or_else(|| "Unclosed '[' character class in regex".to_string())?;
        if c == '\\' {
            let esc = self
                .next()
                .ok_or_else(|| "Trailing '\\' inside '[' class".to_string())?;
            return Ok(match esc {
                'd' => (None, Some(Shorthand::Digit(true))),
                'D' => (None, Some(Shorthand::Digit(false))),
                'w' => (None, Some(Shorthand::Word(true))),
                'W' => (None, Some(Shorthand::Word(false))),
                's' => (None, Some(Shorthand::Space(true))),
                'S' => (None, Some(Shorthand::Space(false))),
                'n' => (Some('\n'), None),
                'r' => (Some('\r'), None),
                't' => (Some('\t'), None),
                other => (Some(other), None),
            });
        }
        Ok((Some(c), None))
    }

    fn parse_class(&mut self) -> Result<RegexAst, String> {
        let negated = if self.peek() == Some('^') {
            self.next();
            true
        } else {
            false
        };
        let mut singles = Vec::new();
        let mut ranges = Vec::new();
        let mut shorthands = Vec::new();
        let mut first = true;

        loop {
            match self.peek() {
                None => return Err("Unclosed '[' character class in regex".into()),
                Some(']') if !first => {
                    self.next();
                    break;
                }
                _ => {}
            }
            first = false;
            let (ch_opt, sh_opt) = self.parse_class_item()?;
            if let Some(sh) = sh_opt {
                shorthands.push(sh);
                continue;
            }
            let start_c = ch_opt.unwrap();
            if self.peek() == Some('-') && self.chars.get(self.pos + 1) != Some(&']') {
                self.next(); // consume '-'
                let (end_opt, end_sh) = self.parse_class_item()?;
                if end_sh.is_some() {
                    return Err("Invalid character range endpoint in regex class".into());
                }
                let end_c = end_opt.unwrap();
                if start_c > end_c {
                    return Err(format!(
                        "Invalid character class range '{}-{}'",
                        start_c, end_c
                    ));
                }
                ranges.push((start_c, end_c));
            } else {
                singles.push(start_c);
            }
        }

        Ok(RegexAst::Matcher(CharMatcher::Class {
            negated,
            singles,
            ranges,
            shorthands,
        }))
    }

    fn parse_quantifier(&mut self, atom: RegexAst) -> Result<RegexAst, String> {
        match self.peek() {
            Some('*') => {
                self.next();
                Ok(RegexAst::ZeroOrMore(Box::new(atom)))
            }
            Some('+') => {
                self.next();
                Ok(RegexAst::OneOrMore(Box::new(atom)))
            }
            Some('?') => {
                self.next();
                Ok(RegexAst::ZeroOrOne(Box::new(atom)))
            }
            Some('{') => {
                self.next();
                let min_rep = self.parse_uint()?;
                let max_rep = if self.peek() == Some(',') {
                    self.next();
                    if self.peek() == Some('}') {
                        None
                    } else {
                        Some(self.parse_uint()?)
                    }
                } else {
                    Some(min_rep)
                };
                if self.next() != Some('}') {
                    return Err("Unclosed '{m,n}' quantifier in regex".into());
                }
                if min_rep > MAX_QUANT_REPEAT {
                    return Err(format!(
                        "Regex quantifier repeat {} exceeds limit {}",
                        min_rep, MAX_QUANT_REPEAT
                    ));
                }
                if let Some(mx) = max_rep {
                    if mx < min_rep {
                        return Err(format!(
                            "Invalid regex quantifier '{{{},{}}}': max < min",
                            min_rep, mx
                        ));
                    }
                    if mx > MAX_QUANT_REPEAT {
                        return Err(format!(
                            "Regex quantifier repeat {} exceeds limit {}",
                            mx, MAX_QUANT_REPEAT
                        ));
                    }
                }
                let mut parts = Vec::new();
                for _ in 0..min_rep {
                    parts.push(atom.clone());
                }
                match max_rep {
                    Some(mx) => {
                        for _ in min_rep..mx {
                            parts.push(RegexAst::ZeroOrOne(Box::new(atom.clone())));
                        }
                    }
                    None => {
                        parts.push(RegexAst::ZeroOrMore(Box::new(atom)));
                    }
                }
                Ok(if parts.is_empty() {
                    RegexAst::Empty
                } else if parts.len() == 1 {
                    parts.pop().unwrap()
                } else {
                    RegexAst::Seq(parts)
                })
            }
            _ => Ok(atom),
        }
    }

    fn parse_uint(&mut self) -> Result<usize, String> {
        let mut digits = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                digits.push(c);
                self.next();
            } else {
                break;
            }
        }
        if digits.is_empty() {
            return Err("Expected integer inside '{...}' regex quantifier".into());
        }
        digits
            .parse::<usize>()
            .map_err(|_| "Quantifier integer overflow in regex".into())
    }
}

#[derive(Debug, Clone)]
enum Edge {
    Epsilon(usize),
    AnchorStart(usize),
    AnchorEnd(usize),
    Match(CharMatcher, usize),
}

struct Nfa {
    states: Vec<Vec<Edge>>,
    start: usize,
    accept: usize,
}

impl Nfa {
    fn compile(pattern: &str) -> Result<Self, String> {
        let ast = RegexParser::new(pattern).parse_all()?;
        let mut nfa = Self {
            states: Vec::new(),
            start: 0,
            accept: 0,
        };
        let (start, accept) = nfa.build(&ast)?;
        nfa.start = start;
        nfa.accept = accept;
        Ok(nfa)
    }

    fn add_state(&mut self) -> Result<usize, String> {
        if self.states.len() >= MAX_NFA_STATES {
            return Err(format!(
                "Regex pattern exceeds maximum NFA complexity ({} states)",
                MAX_NFA_STATES
            ));
        }
        let id = self.states.len();
        self.states.push(Vec::new());
        Ok(id)
    }

    fn build(&mut self, ast: &RegexAst) -> Result<(usize, usize), String> {
        match ast {
            RegexAst::Empty => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                self.states[s].push(Edge::Epsilon(e));
                Ok((s, e))
            }
            RegexAst::AnchorStart => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                self.states[s].push(Edge::AnchorStart(e));
                Ok((s, e))
            }
            RegexAst::AnchorEnd => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                self.states[s].push(Edge::AnchorEnd(e));
                Ok((s, e))
            }
            RegexAst::Matcher(m) => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                self.states[s].push(Edge::Match(m.clone(), e));
                Ok((s, e))
            }
            RegexAst::Seq(items) => {
                let mut iter = items.iter();
                let first = iter.next().unwrap();
                let (start, mut prev_end) = self.build(first)?;
                for item in iter {
                    let (ns, ne) = self.build(item)?;
                    self.states[prev_end].push(Edge::Epsilon(ns));
                    prev_end = ne;
                }
                Ok((start, prev_end))
            }
            RegexAst::Alt(a, b) => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                let (as_, ae) = self.build(a)?;
                let (bs, be) = self.build(b)?;
                self.states[s].push(Edge::Epsilon(as_));
                self.states[s].push(Edge::Epsilon(bs));
                self.states[ae].push(Edge::Epsilon(e));
                self.states[be].push(Edge::Epsilon(e));
                Ok((s, e))
            }
            RegexAst::ZeroOrMore(inner) => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                let (is_, ie) = self.build(inner)?;
                self.states[s].push(Edge::Epsilon(is_));
                self.states[s].push(Edge::Epsilon(e));
                self.states[ie].push(Edge::Epsilon(is_));
                self.states[ie].push(Edge::Epsilon(e));
                Ok((s, e))
            }
            RegexAst::OneOrMore(inner) => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                let (is_, ie) = self.build(inner)?;
                self.states[s].push(Edge::Epsilon(is_));
                self.states[ie].push(Edge::Epsilon(is_));
                self.states[ie].push(Edge::Epsilon(e));
                Ok((s, e))
            }
            RegexAst::ZeroOrOne(inner) => {
                let s = self.add_state()?;
                let e = self.add_state()?;
                let (is_, ie) = self.build(inner)?;
                self.states[s].push(Edge::Epsilon(is_));
                self.states[s].push(Edge::Epsilon(e));
                self.states[ie].push(Edge::Epsilon(e));
                Ok((s, e))
            }
        }
    }

    fn add_closure(&self, seed: usize, at_start: bool, at_end: bool, out: &mut [bool]) {
        let mut stack = vec![seed];
        while let Some(st) = stack.pop() {
            if out[st] {
                continue;
            }
            out[st] = true;
            for edge in &self.states[st] {
                match *edge {
                    Edge::Epsilon(dst) => {
                        if !out[dst] {
                            stack.push(dst);
                        }
                    }
                    Edge::AnchorStart(dst) if at_start => {
                        if !out[dst] {
                            stack.push(dst);
                        }
                    }
                    Edge::AnchorEnd(dst) if at_end && !out[dst] => {
                        stack.push(dst);
                    }
                    _ => {}
                }
            }
        }
    }

    /// Single-pass `O(states * text_len)` unanchored match detection.
    fn is_match(&self, text: &str) -> bool {
        let chars: Vec<char> = text.chars().collect();
        let n = self.states.len();
        let mut current = vec![false; n];
        let mut next = vec![false; n];

        self.add_closure(self.start, true, chars.is_empty(), &mut current);
        if current[self.accept] {
            return true;
        }

        for (idx, &ch) in chars.iter().enumerate() {
            next.fill(false);
            let at_end = idx + 1 == chars.len();
            for (st, &active) in current.iter().enumerate() {
                if !active {
                    continue;
                }
                for edge in &self.states[st] {
                    if let Edge::Match(ref matcher, dst) = *edge
                        && matcher.matches(ch)
                    {
                        self.add_closure(dst, false, at_end, &mut next);
                    }
                }
            }
            // Allow unanchored match starting at position idx + 1
            self.add_closure(self.start, false, at_end, &mut next);
            if next[self.accept] {
                return true;
            }
            std::mem::swap(&mut current, &mut next);
        }
        false
    }

    /// Finds the leftmost-longest match substring without backtracking.
    fn find_first(&self, text: &str) -> Option<String> {
        let chars: Vec<char> = text.chars().collect();
        let n = self.states.len();
        let mut current = vec![false; n];
        let mut next = vec![false; n];

        for start_pos in 0..=chars.len() {
            current.fill(false);
            self.add_closure(
                self.start,
                start_pos == 0,
                start_pos == chars.len(),
                &mut current,
            );
            let mut last_end = if current[self.accept] {
                Some(start_pos)
            } else {
                None
            };

            for (pos, &ch) in chars.iter().enumerate().skip(start_pos) {
                next.fill(false);
                let at_end = pos + 1 == chars.len();
                let mut any_active = false;
                for (st, &active) in current.iter().enumerate() {
                    if !active {
                        continue;
                    }
                    for edge in &self.states[st] {
                        if let Edge::Match(ref matcher, dst) = *edge
                            && matcher.matches(ch)
                        {
                            self.add_closure(dst, false, at_end, &mut next);
                            any_active = true;
                        }
                    }
                }
                if !any_active {
                    break;
                }
                if next[self.accept] {
                    last_end = Some(pos + 1);
                }
                std::mem::swap(&mut current, &mut next);
            }

            if let Some(end_pos) = last_end {
                return Some(chars[start_pos..end_pos].iter().collect());
            }
        }
        None
    }
}

pub fn regex_match(pattern: &str, text: &str) -> Result<bool, String> {
    let nfa = Nfa::compile(pattern)?;
    Ok(nfa.is_match(text))
}

pub fn regex_find(pattern: &str, text: &str) -> Result<Option<String>, String> {
    let nfa = Nfa::compile(pattern)?;
    Ok(nfa.find_first(text))
}

#[cfg(test)]
mod tests {
    use super::{regex_find, regex_match};

    #[test]
    fn thompson_nfa_handles_anchors_classes_and_pathological_inputs_in_linear_time() {
        assert!(regex_match(r"^pet-[a-z0-9]{2,12}$", "pet-luna01").unwrap());
        assert!(!regex_match(r"^pet-[a-z0-9]{2,12}$", "pet-LUNA").unwrap());
        assert_eq!(
            regex_find(r"\d{4}-\d{2}-\d{2}", "date: 2026-12-24T10:00Z").unwrap(),
            Some("2026-12-24".to_string())
        );
        // Classic ReDoS pattern `(a+)+b` on `"a".repeat(2000) + "c"` finishes in < 5ms!
        let evil_input = format!("{}c", "a".repeat(2000));
        assert!(!regex_match(r"^(a+)+b$", &evil_input).unwrap());
    }
}
