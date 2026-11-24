//! A source location for reviewing the target of a link fixture. This is a
//! syntactic observation. Only the public test can establish target existence.
use super::AuthoredTests;
use serde::Serialize;
use syn::{
    visit::{self, Visit},
    Expr, ExprCall, ItemFn, Lit,
};

#[derive(Debug, Serialize)]
pub(super) struct LiteralTarget {
    function: String,
    literal_target: String,
}

pub(super) fn inspect(tests: &AuthoredTests, path: &str, source: &str) -> Option<LiteralTarget> {
    if !path.ends_with(".rs") || !source.contains("symlink") || !tests.requests_link_case(path) {
        return None;
    }
    literal_target(source)
}

fn literal_target(source: &str) -> Option<LiteralTarget> {
    let file = syn::parse_file(source).ok()?;
    let mut calls = Calls::default();
    calls.visit_file(&file);
    if calls.count == 1 {
        calls.target
    } else {
        None
    }
}

#[derive(Default)]
struct Calls {
    function: Option<String>,
    count: usize,
    target: Option<LiteralTarget>,
}

impl<'ast> Visit<'ast> for Calls {
    fn visit_item_fn(&mut self, function: &'ast ItemFn) {
        let previous = self.function.replace(function.sig.ident.to_string());
        visit::visit_item_fn(self, function);
        self.function = previous;
    }

    fn visit_expr_call(&mut self, call: &'ast ExprCall) {
        if let Expr::Path(path) = &*call.func {
            if path.path.segments.last().is_some_and(|s| {
                s.ident == "symlink" || s.ident == "symlink_file" || s.ident == "symlink_dir"
            }) {
                self.count += 1;
                if let (Some(function), Some(Expr::Lit(target))) =
                    (&self.function, call.args.first())
                {
                    if let Lit::Str(literal) = &target.lit {
                        let value = literal.value();
                        if !value.is_empty()
                            && value.len() <= 128
                            && !value.chars().any(char::is_control)
                        {
                            self.target = Some(LiteralTarget {
                                function: function.clone(),
                                literal_target: value,
                            });
                        }
                    }
                }
            }
        }
        visit::visit_expr_call(self, call);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifies_only_an_unambiguous_direct_literal_in_rust_syntax() {
        let source = r##"fn verify() {
            // symlink("not-a-call", a);
            let _ = r#"symlink("also-not-a-call", b)"#;
            std::os::unix::fs::symlink(
                r#"some-file"#, &path)?;
        }"##;
        let found = literal_target(source).unwrap();
        assert_eq!(
            (found.function.as_str(), found.literal_target.as_str()),
            ("verify", "some-file")
        );
        for other in [
            format!("{source}\nfn positive() {{ symlink(saved, path); }}"),
            "fn test() { symlink(saved, path); }".into(),
            "fn incomplete() { symlink(\"literal\", ".into(),
            "fn test() { symlink(\"a\\nb\", path); }".into(),
            "fn notes() { println!(\"symlink(a,b)\"); }".into(),
        ] {
            assert!(literal_target(&other).is_none(), "{other}");
        }
    }
}
