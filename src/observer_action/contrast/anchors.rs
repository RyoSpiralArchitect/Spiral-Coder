//! Literal anchors, not a language classifier. A free paraphrase can miss,
//! and even an exact quote does not establish a correct interpretation.
use super::{Omission, OutputComparison, Toggle};

// Ignore presentation characters. Keep operators and decimal points so
// inversions, neighbouring digits and unrelated values cannot fill a slot.
fn tokens(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let n = rest
            .as_bytes()
            .iter()
            .take_while(|c| c.is_ascii_alphanumeric() || **c == b'_')
            .count();
        if n > 0 {
            parts.push(&rest[..n]);
            rest = &rest[n..];
        } else {
            let Some(c) = rest.chars().next() else { break };
            if !c.is_whitespace() && !matches!(c, '"' | '\'' | '*' | '\u{60}') {
                parts.push(&rest[..c.len_utf8()]);
            }
            rest = &rest[c.len_utf8()..];
        }
    }
    parts
}

impl Omission {
    // Both counts near the field or a lookup containing its whole label.
    // Co-occurrence alone proves neither operand order nor the computation.
    pub(super) fn operands(&self, text: &str) -> bool {
        let words = tokens(text);
        let smaller = self.explicit.to_string();
        let larger = (self.explicit + self.missing).to_string();
        words.windows(words.len().clamp(1, 24)).any(|w| {
            w.contains(&smaller.as_str())
                && w.contains(&larger.as_str())
                && w.iter()
                    .any(|s| **s == self.field || s.split('_').any(|part| part == self.label))
        })
    }

    pub(super) fn cited(&self, text: &str) -> bool {
        let equation = format!(
            "{}+{}={}",
            self.explicit,
            self.missing,
            self.explicit + self.missing
        );
        let equation = tokens(&equation);
        let words = tokens(text);
        words.windows(equation.len()).enumerate().any(|(i, w)| {
            w == equation
                && !i
                    .checked_sub(1)
                    .is_some_and(|j| matches!(words[j], "-" | "." | "+"))
                && !(words.get(i + w.len()) == Some(&".")
                    && words
                        .get(i + w.len() + 1)
                        .is_some_and(|v| v.parse::<u64>().is_ok()))
                && words[i.saturating_sub(24)..(i + w.len() + 24).min(words.len())]
                    .contains(&self.field.as_str())
        })
    }
}

impl Toggle {
    pub(super) fn cited(&self, text: &str) -> bool {
        let words = tokens(text);
        let field = self.field.as_str();
        let cites = |v: &str| {
            words
                .windows(3)
                .any(|w| w[0] == field && matches!(w[1], "=" | ":") && w[2] == v)
        };
        cites("true") && cites("false")
    }
}

pub(super) fn pair(text: &str, pair: &OutputComparison) -> bool {
    let words = tokens(text);
    pair.fields.iter().any(|(name, values)| {
        let pattern = format!("{name}:{}->{}", values.observed, values.target);
        let pattern = tokens(&pattern);
        words.windows(pattern.len()).any(|w| w == pattern)
    })
}
