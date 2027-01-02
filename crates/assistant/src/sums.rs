//! Plain sums, such as "what is 15% of 200?". They are worked out here, never by a model.

/// Above this, a number with a fraction is no longer exact.
const MOST: f64 = 1e15;
const ASKS: &[&str] = &[
    "what is",
    "what's",
    "whats",
    "how much is",
    "calculate",
    "compute",
    "work out",
    "solve",
];

/// The answer to a sum, or `None` for everything else.
#[must_use]
pub fn sum(request: &str) -> Option<String> {
    let text = request
        .trim()
        .trim_end_matches(['?', '.', '=', ' ', '!'])
        .to_lowercase();
    let (asked, text) = ASKS
        .iter()
        .find_map(|start| Some((true, text.strip_prefix(start)?.strip_prefix(' ')?)))
        .unwrap_or((false, text.as_str()));
    let mut signs = text.to_owned();
    for (word, sign) in [
        ("multiplied by", "*"),
        ("divided by", "/"),
        ("percent of", "% of"),
        ("times", "*"),
        ("plus", "+"),
        ("minus", "-"),
        ("×", "*"),
        ("÷", "/"),
        ("−", "-"),
        ("% of", "%*"),
    ] {
        signs = signs.replace(word, sign);
    }
    // "3 x 4"
    signs = signs.replace(" x ", " * ");
    // "2025-12" and "3/4" may be dates or names. With "what is" they are sums.
    if signs.len() > 100 || !(asked || signs.contains(['+', '*'])) {
        return None;
    }
    if !signs
        .chars()
        .all(|sign| sign.is_ascii_digit() || " .,+-*/()%".contains(sign))
        || !signs.contains(['+', '-', '*', '/'])
    {
        return None;
    }
    let signs: Vec<char> = signs
        .chars()
        .filter(|sign| !matches!(sign, ' ' | ','))
        .collect();
    // "12 5" is not 125, and "1,5" means different things to different people.
    if text.contains(',') && !grouped(text) || gap(text) {
        return None;
    }
    let mut reader = Reader {
        signs: &signs,
        at: 0,
        depth: 0,
    };
    let result = reader.terms()?;
    if reader.at != signs.len() {
        return None;
    }
    match result {
        Value::NoAnswer => Some("A number cannot be divided by zero.".into()),
        Value::Is(number) if number.abs() < MOST => {
            Some(format!("{} = {}", text.trim(), shown(number)))
        }
        Value::Is(_) => None,
    }
}

/// Every comma is followed by groups as in "1,250" or "1,25,000".
fn grouped(text: &str) -> bool {
    text.split(|sign: char| !(sign.is_ascii_digit() || sign == ','))
        .filter(|number| number.contains(','))
        .all(|number| {
            let groups: Vec<&str> = number.split(',').collect();
            groups.last().is_some_and(|last| last.len() == 3)
                && groups.iter().all(|one| (1..=3).contains(&one.len()))
        })
}

/// Two numbers with only a space between them.
fn gap(text: &str) -> bool {
    let parts: Vec<&str> = text.split_whitespace().collect();
    parts.windows(2).any(|two| {
        two[0].ends_with(|sign: char| sign.is_ascii_digit())
            && two[1].starts_with(|sign: char| sign.is_ascii_digit())
    })
}

fn shown(number: f64) -> String {
    let text = format!("{number:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

#[derive(Clone, Copy)]
enum Value {
    Is(f64),
    /// Divided by zero.
    NoAnswer,
}

impl Value {
    fn with(self, other: Self, work: impl Fn(f64, f64) -> f64) -> Self {
        match (self, other) {
            (Self::Is(a), Self::Is(b)) => {
                let result = work(a, b);
                if result.is_finite() {
                    Self::Is(result)
                } else {
                    Self::NoAnswer
                }
            }
            _ => Self::NoAnswer,
        }
    }
}

struct Reader<'a> {
    signs: &'a [char],
    at: usize,
    depth: usize,
}

impl Reader<'_> {
    fn next_is(&mut self, sign: char) -> bool {
        let is = self.signs.get(self.at) == Some(&sign);
        self.at += usize::from(is);
        is
    }

    fn terms(&mut self) -> Option<Value> {
        let mut total = self.factors()?;
        loop {
            if self.next_is('+') {
                total = total.with(self.factors()?, |a, b| a + b);
            } else if self.next_is('-') {
                total = total.with(self.factors()?, |a, b| a - b);
            } else {
                return Some(total);
            }
        }
    }

    fn factors(&mut self) -> Option<Value> {
        let mut total = self.number()?;
        loop {
            if self.next_is('*') {
                total = total.with(self.number()?, |a, b| a * b);
            } else if self.next_is('/') {
                total = total.with(self.number()?, |a, b| a / b);
            } else {
                return Some(total);
            }
        }
    }

    fn number(&mut self) -> Option<Value> {
        if self.depth > 20 {
            return None;
        }
        self.depth += 1;
        let value = if self.next_is('-') {
            self.number()?.with(Value::Is(-1.0), |a, b| a * b)
        } else if self.next_is('(') {
            let inside = self.terms()?;
            if !self.next_is(')') {
                return None;
            }
            inside
        } else {
            let start = self.at;
            while self
                .signs
                .get(self.at)
                .is_some_and(|sign| sign.is_ascii_digit() || *sign == '.')
            {
                self.at += 1;
            }
            Value::Is(
                self.signs[start..self.at]
                    .iter()
                    .collect::<String>()
                    .parse()
                    .ok()?,
            )
        };
        self.depth -= 1;
        Some(if self.next_is('%') {
            value.with(Value::Is(100.0), |a, b| a / b)
        } else {
            value
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums_are_worked_out() {
        for (asked, answer) in [
            ("What is 12 * 7?", "12 * 7 = 84"),
            ("12 + 7", "12 + 7 = 19"),
            ("what's 15% of 200", "15% of 200 = 30"),
            ("calculate 2 + 3 x 4", "2 + 3 x 4 = 14"),
            ("what is 0.1 plus 0.2", "0.1 plus 0.2 = 0.3"),
            ("what is (1,250 - 250) / 4", "(1,250 - 250) / 4 = 250"),
            (
                "what is 5 divided by 0",
                "A number cannot be divided by zero.",
            ),
        ] {
            assert_eq!(sum(asked).as_deref(), Some(answer), "{asked}");
        }
    }

    #[test]
    fn names_dates_and_questions_are_no_sums() {
        for asked in [
            "2025-12",
            "3/4",
            "invoice 12 + 7",
            "what is 12",
            "what is the rent",
            "12 5 + 1",
            "what is 1,5 + 2",
            "",
            "what is 5 +",
            "what is ((((((((((((((((((((((((1+1",
        ] {
            assert_eq!(sum(asked), None, "{asked}");
        }
    }
}
