//! Bind displayed unittest lines to the two source operands only when a single
//! positional expression explicitly reads stdout. Unrecognized syntax keeps the raw frame.
use serde_json::{json, Value};

fn dotted_name(s: &str) -> bool {
    s.split('.').all(|part| {
        let mut chars = part.bytes();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == b'_')
    })
}

fn simple_expr(expr: &str) -> bool {
    dotted_name(expr)
        || expr
            .strip_suffix(')')
            .and_then(|s| s.split_once('('))
            .is_some_and(|(callee, arg)| {
                dotted_name(callee) && (arg.is_empty() || dotted_name(arg))
            })
}

fn reads_stdout(expr: &str) -> bool {
    let member = expr
        .strip_prefix("json.loads(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(expr);
    member.strip_suffix(".stdout").is_some_and(dotted_name)
}

pub(super) fn bind(assertion: &str, frame: &str) -> Option<Value> {
    use super::super::governor_signals::split_top_level_args;
    let args = split_top_level_args(
        assertion
            .strip_prefix("self.assertEqual(")?
            .strip_suffix(')')?,
    );
    if !(2..=3).contains(&args.len()) || !args.iter().all(|s| simple_expr(s)) {
        return None;
    }
    let stdout_index = match (reads_stdout(&args[0]), reads_stdout(&args[1])) {
        (true, false) => 0,
        (false, true) => 1,
        _ => return None,
    };
    let (header, rows) =
        frame.split_once("\nAssertion difference (- first operand, + second operand):\n")?;
    let rows = rows.strip_suffix("\n[end focused unittest comparison]")?;
    let mut lines = [Vec::new(), Vec::new()];
    for row in rows.lines() {
        if let Some(s) = row.strip_prefix("- ") {
            lines[0].push(s);
        } else if let Some(s) = row.strip_prefix("+ ") {
            lines[1].push(s);
        } else {
            return None;
        }
    }
    if lines.iter().any(Vec::is_empty) {
        return None;
    }
    let positions = ["first (-)", "second (+)"];
    let operand =
        |i: usize| json!({"expression":args[i],"position":positions[i],"changed_lines":lines[i]});
    Some(
        json!({"capture":header,"stdout_operand":operand(stdout_index),"compared_with":operand(1-stdout_index)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    const FRAME: &str = "Focused unittest: example.T.test_total tests: 1\nAssertion input label: sample=x\nAssertion difference (- first operand, + second operand):\n-   value 2\n+   value 3\n[end focused unittest comparison]";
    #[test]
    fn swapped_assertions_bind_output_by_source_order() {
        let forward = bind(
            "self.assertEqual(json.loads(result.stdout), expected(sample), context)",
            FRAME,
        )
        .unwrap();
        let reversed = bind(
            "self.assertEqual(expected(sample), json.loads(result.stdout), context)",
            FRAME,
        )
        .unwrap();
        assert_eq!(
            forward["stdout_operand"]["changed_lines"],
            json!(["  value 2"])
        );
        assert_eq!(
            reversed["stdout_operand"]["changed_lines"],
            json!(["  value 3"])
        );
        assert_eq!(
            forward["compared_with"]["expression"],
            reversed["compared_with"]["expression"]
        );
    }
    #[test]
    fn ambiguous_incomplete_and_complex_inputs_keep_the_native_frame() {
        for expr in [
            "self.assertEqual(a.stdout, b.stdout)",
            "self.assertEqual(actual, expected)",
            "self.assertEqual(result.stdout, render(a, b))",
            "self.assertEqual(want, second=result.stdout)",
            "# self.assertEqual(result.stdout, want)",
        ] {
            assert!(bind(expr, FRAME).is_none(), "{expr}");
        }
        for bad in [
            FRAME.replace("+   value 3", "?   value 3"),
            FRAME.replace("-   value 2\n", ""),
            FRAME.replace("[end focused unittest comparison]", ""),
        ] {
            assert!(bind("self.assertEqual(want, result.stdout)", &bad).is_none());
        }
    }
}
