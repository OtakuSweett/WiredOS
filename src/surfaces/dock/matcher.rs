//! Matcher de regex propio (átomos, clases y cuantificadores) usado por
//! `ignored_app_regexes`.

pub(super) fn regex_matches(pattern: &str, text: &str) -> bool {
    let text_lower = text.to_lowercase();
    for branch in pattern.split('|') {
        if branch.is_empty() {
            continue;
        }
        if branch_matches(&branch.to_lowercase(), &text_lower) {
            return true;
        }
    }
    false
}

#[derive(Clone)]
enum Atom {
    Any,
    Lit(char),
    Class(Vec<(char, char)>, bool),
}

#[derive(Clone, Copy)]
enum Quant {
    One,
    ZeroOrMore,
    OneOrMore,
    Optional,
}

fn parse_branch(pat: &str) -> (bool, bool, Vec<(Atom, Quant)>) {
    let mut chars: Vec<char> = pat.chars().collect();
    let anchored_start = chars.first() == Some(&'^');
    if anchored_start {
        chars.remove(0);
    }
    let anchored_end = chars.last() == Some(&'$');
    if anchored_end {
        chars.pop();
    }

    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let atom = match chars[i] {
            '\\' if i + 1 < chars.len() => {
                i += 1;
                Atom::Lit(chars[i])
            }
            '.' => Atom::Any,
            '[' => {
                let mut j = i + 1;
                let negated = chars.get(j) == Some(&'^');
                if negated {
                    j += 1;
                }
                let mut ranges = Vec::new();
                while j < chars.len() && chars[j] != ']' {
                    if j + 2 < chars.len() && chars[j + 1] == '-' && chars[j + 2] != ']' {
                        ranges.push((chars[j], chars[j + 2]));
                        j += 3;
                    } else {
                        ranges.push((chars[j], chars[j]));
                        j += 1;
                    }
                }
                i = j.min(chars.len().saturating_sub(1));
                Atom::Class(ranges, negated)
            }
            c => Atom::Lit(c),
        };
        i += 1;

        let quant = match chars.get(i) {
            Some('*') => {
                i += 1;
                Quant::ZeroOrMore
            }
            Some('+') => {
                i += 1;
                Quant::OneOrMore
            }
            Some('?') => {
                i += 1;
                Quant::Optional
            }
            _ => Quant::One,
        };
        tokens.push((atom, quant));
    }

    (anchored_start, anchored_end, tokens)
}

fn atom_matches(atom: &Atom, c: char) -> bool {
    match atom {
        Atom::Any => true,
        Atom::Lit(target) => *target == c,
        Atom::Class(ranges, negated) => {
            let hit = ranges.iter().any(|(a, b)| c >= *a && c <= *b);
            if *negated { !hit } else { hit }
        }
    }
}

fn match_from(
    tokens: &[(Atom, Quant)],
    chars: &[char],
    ti: usize,
    ci: usize,
    end_req: bool,
) -> bool {
    if ti == tokens.len() {
        return !end_req || ci == chars.len();
    }
    let (ref atom, quant) = tokens[ti];
    match quant {
        Quant::One => {
            ci < chars.len()
                && atom_matches(atom, chars[ci])
                && match_from(tokens, chars, ti + 1, ci + 1, end_req)
        }
        Quant::Optional => {
            (ci < chars.len()
                && atom_matches(atom, chars[ci])
                && match_from(tokens, chars, ti + 1, ci + 1, end_req))
                || match_from(tokens, chars, ti + 1, ci, end_req)
        }
        Quant::ZeroOrMore => {
            let mut end = ci;
            while end < chars.len() && atom_matches(atom, chars[end]) {
                end += 1;
            }
            for k in (ci..=end).rev() {
                if match_from(tokens, chars, ti + 1, k, end_req) {
                    return true;
                }
            }
            false
        }
        Quant::OneOrMore => {
            if ci >= chars.len() || !atom_matches(atom, chars[ci]) {
                return false;
            }
            let mut end = ci + 1;
            while end < chars.len() && atom_matches(atom, chars[end]) {
                end += 1;
            }
            for k in ((ci + 1)..=end).rev() {
                if match_from(tokens, chars, ti + 1, k, end_req) {
                    return true;
                }
            }
            false
        }
    }
}

fn branch_matches(pat: &str, text: &str) -> bool {
    let (anchored_start, anchored_end, tokens) = parse_branch(pat);
    let chars: Vec<char> = text.chars().collect();
    if anchored_start {
        return match_from(&tokens, &chars, 0, 0, anchored_end);
    }
    for start in 0..=chars.len() {
        if match_from(&tokens, &chars, 0, start, anchored_end) {
            return true;
        }
    }
    false
}
