//! Give a count mismatch its local input context. This is a source comparison,
//! not a claim that the program consumed these rows or applied any default.
use super::{json_keys, repeated_input, AuthoredTests, Comparison, Site};
use proc_macro2::{Delimiter, TokenTree};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use syn::{punctuated::Punctuated, visit::Visit, Expr, Item, Lit, Stmt, Token};

const MAX_ROWS: usize = 8;

#[derive(Debug, Serialize)]
pub(in super::super) struct Omissions {
    field: String,
    absent_at: Vec<usize>,
    explicit_at: BTreeMap<String, Vec<usize>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    if_default: Option<CountCheck>,
    #[serde(skip)]
    pub(super) adjacent: Option<json_keys::Adjacent>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) next_lookup_to_check: Option<json_keys::FollowUp>,
}

#[derive(Debug, Serialize)]
struct CountCheck {
    value: String,
    explicit_plus_absent: String,
    matches_operand: &'static str,
}

impl Omissions {
    /// Ask about one concrete alternative, without inferring a default from
    /// prose. Require a whole label in the lookup and a fit to BOTH operands.
    fn count_check(&self, lookup: &Expr, pair: &Comparison) -> Option<CountCheck> {
        let (_, key) = json_keys::index(lookup)?;
        let (left, right) = (number(&pair.left)?, number(&pair.right)?);
        let missing = self.absent_at.len() as u64;
        if left.abs_diff(right) != missing {
            return None;
        }
        let mut candidates = self
            .explicit_at
            .iter()
            .filter(|(label, _)| key.split('_').any(|word| word == label.as_str()));
        let (label, lines) = candidates.next()?;
        if candidates.next().is_some() || lines.len() as u64 != left.min(right) {
            return None;
        }
        Some(CountCheck {
            value: label.clone(),
            explicit_plus_absent: format!("{} + {missing} = {}", lines.len(), left.max(right)),
            matches_operand: if left > right { "left" } else { "right" },
        })
    }
}

type Fields = BTreeMap<String, Vec<TokenTree>>;

#[derive(Default)]
struct Inputs {
    rows: Vec<(usize, Fields)>,
    helper_arrays: Vec<proc_macro2::Group>,
    ambiguous: bool,
}

impl Inputs {
    fn collect(&mut self, array: proc_macro2::Group) -> Option<()> {
        let tokens: Vec<_> = array.stream().into_iter().collect();
        // A list of helper calls supplies no object keys. Never cherry-pick
        // individual objects from a mixed array or two rows on the same line.
        if !tokens
            .iter()
            .any(|t| matches!(t, TokenTree::Group(g) if g.delimiter()==Delimiter::Brace))
        {
            if tokens
                .iter()
                .any(|t| matches!(t, TokenTree::Group(g) if g.delimiter()==Delimiter::Parenthesis))
            {
                self.helper_arrays.push(array);
            }
            return Some(());
        }
        let mut tokens = tokens.into_iter();
        while let Some(token) = tokens.next() {
            let TokenTree::Group(object) = token else {
                return None;
            };
            let line = object.span_open().start().line;
            if self.rows.len() >= MAX_ROWS
                || self.rows.last().is_some_and(|(prev, _)| *prev >= line)
            {
                return None;
            }
            self.rows
                .push((line, json_keys::entries(&object)?.into_iter().collect()));
            if let Some(separator) = tokens.next() {
                if !matches!(separator, TokenTree::Punct(p) if p.as_char()==',') {
                    return None;
                }
            }
        }
        Some(())
    }

    fn contrast(self, task: &str) -> Option<Omissions> {
        if self.ambiguous || self.rows.len() < 2 {
            return None;
        }
        let keys: BTreeSet<_> = self
            .rows
            .iter()
            .flat_map(|(_, fields)| fields.keys())
            .collect();
        let mut varying = keys.iter().copied().filter(|key| {
            self.rows
                .iter()
                .any(|(_, fields)| !fields.contains_key(*key))
        });
        let field = varying.next()?;
        // Require a shared shape with precisely one optional key. Echo only
        // short literal labels that are already in the human's own request.
        let named = |s: &str| {
            (1..=32).contains(&s.len())
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
                && task
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .any(|w| w == s)
        };
        if keys.len() < 2 || varying.next().is_some() || !named(field) {
            return None;
        }
        let mut result = Omissions {
            field: field.clone(),
            absent_at: Vec::new(),
            explicit_at: BTreeMap::new(),
            if_default: None,
            adjacent: None,
            next_lookup_to_check: None,
        };
        for (line, fields) in &self.rows {
            let Some(tokens) = fields.get(field) else {
                result.absent_at.push(*line);
                continue;
            };
            // Present null, computed expressions and unrecognized values
            // must never be treated as an omitted key.
            let [TokenTree::Literal(lit)] = tokens.as_slice() else {
                return None;
            };
            let value = syn::parse_str::<syn::LitStr>(&lit.to_string())
                .ok()?
                .value();
            if !named(&value) {
                return None;
            }
            result.explicit_at.entry(value).or_default().push(*line);
        }
        Some(result)
    }
}

impl<'ast> Visit<'ast> for Inputs {
    fn visit_expr(&mut self, expr: &'ast Expr) {
        // Only direct setup expressions. In particular skip nested functions,
        // closures, branches, loops, and the contents of other macros.
        let attrs = match expr {
            Expr::Call(e) => &e.attrs,
            Expr::MethodCall(e) => &e.attrs,
            Expr::Reference(e) => &e.attrs,
            Expr::Try(e) => &e.attrs,
            Expr::Paren(e) => &e.attrs,
            Expr::Macro(e) => &e.attrs,
            _ => return,
        };
        if attrs.is_empty() {
            syn::visit::visit_expr(self, expr);
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if !mac.path.is_ident("json")
            && !(mac.path.segments.len() == 2
                && mac.path.segments[0].ident == "serde_json"
                && mac.path.segments[1].ident == "json")
        {
            return;
        }
        let mut tokens = mac.tokens.clone().into_iter();
        if let (Some(TokenTree::Group(array)), None) = (tokens.next(), tokens.next()) {
            if array.delimiter() == Delimiter::Bracket && self.collect(array).is_none() {
                self.ambiguous = true;
            }
        }
    }
}

fn number(s: &str) -> Option<u64> {
    s.strip_prefix("Number(")
        .and_then(|s| s.strip_suffix(')'))
        .unwrap_or(s)
        .parse()
        .ok()
}

fn counts(pair: &Comparison) -> bool {
    matches!((number(&pair.left),number(&pair.right)),(Some(a),Some(b)) if a!=b)
}

pub(super) struct Projection {
    pub(super) omissions: Option<Omissions>,
    repeated: Option<repeated_input::Control>,
}

pub(super) fn project(file: &syn::File, site: &Site, task: &str) -> Option<Projection> {
    let pair = site.assertion.as_ref().filter(|a| counts(a))?;
    let name = site.test_name.as_deref()?;
    let mut inputs = Inputs::default();
    let test = file.items.iter().find_map(|item| match item {
        Item::Fn(f) if f.sig.ident == name && f.attrs.iter().any(|a| a.path().is_ident("test")) => {
            Some(f)
        }
        _ => None,
    })?;
    for (i, stmt) in test.block.stmts.iter().enumerate() {
        match stmt {
            Stmt::Macro(s)
                if s.mac.path.is_ident("assert_eq")
                    && s.mac.bang_token.span.start().line == site.line =>
            {
                let args = s
                    .mac
                    .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
                    .ok()?;
                let literal = |e: &Expr| match e {
                    Expr::Lit(l) => match &l.lit {
                        Lit::Int(n) => n.base10_parse::<u64>().ok(),
                        _ => None,
                    },
                    _ => None,
                };
                if args.len() != 2 {
                    return None;
                }
                let lookup = match (literal(&args[0]), literal(&args[1])) {
                    (Some(n), None) if number(&pair.left) == Some(n) => &args[1],
                    (None, Some(n)) if number(&pair.right) == Some(n) => &args[0],
                    _ => return None,
                };
                let repeated = match inputs.helper_arrays.as_slice() {
                    [array] if !inputs.ambiguous && json_keys::index(lookup).is_some() => {
                        repeated_input::project(file, array)
                    }
                    _ => None,
                };
                let mut omissions = inputs.contrast(task);
                if let Some(rows) = &mut omissions {
                    rows.if_default = rows.count_check(lookup, pair);
                    if rows.if_default.is_some() && s.attrs.is_empty() {
                        rows.adjacent = test
                            .block
                            .stmts
                            .get(i + 1)
                            .and_then(|next| json_keys::adjacent(lookup, next));
                    }
                }
                return Some(Projection {
                    omissions,
                    repeated,
                });
            }
            Stmt::Local(local) if local.attrs.is_empty() => {
                if let Some(init) = &local.init {
                    inputs.visit_expr(&init.expr);
                }
            }
            Stmt::Expr(e, _) => inputs.visit_expr(e),
            _ => {}
        }
    }
    None
}

pub(super) fn attach(
    sites: &mut [Site],
    tests: &AuthoredTests,
    root: &str,
    path: &str,
    task: &str,
) {
    if !sites
        .iter()
        .any(|s| s.assertion.as_ref().is_some_and(counts))
    {
        return;
    }
    let Some(source) = tests.current_authored_text(root, path) else {
        return;
    };
    if !source.contains("json") {
        return;
    }
    let Ok(file) = syn::parse_file(source) else {
        return;
    };
    let prose = task.split("<task_requirements>").next().unwrap_or_default();
    for site in sites {
        if let Some(rows) = project(&file, site, prose) {
            if let Some(pair) = &mut site.assertion {
                pair.input_omissions = rows.omissions;
                pair.repeated_input = rows.repeated;
            }
        }
    }
}
