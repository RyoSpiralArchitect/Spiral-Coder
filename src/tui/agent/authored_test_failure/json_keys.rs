//! A Null lookup in an authored Rust test may use a different key from the
//! displayed json! object. Show quoted names only. Do not select a replacement.
use super::Site;
use crate::file_tools::read_range::{bounded_workspace_text, observed_source};
use proc_macro2::{Delimiter, Group, TokenTree};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;
use syn::{punctuated::Punctuated, visit::Visit, Expr, Lit, Stmt, Token};

#[derive(Debug, Serialize)]
pub(super) struct Difference {
    asserted_path: [String; 2],
    visible_keys: Vec<String>,
    source: String,
    line: usize,
    read_call_id: String,
}

fn name(literal: &syn::LitStr) -> Option<String> {
    let text = literal.value();
    (matches!(text.len(), 1..=64) && text.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
        .then_some(text)
}

pub(super) fn index(expr: &Expr) -> Option<(&Expr, String)> {
    let Expr::Index(i) = expr else { return None };
    let Expr::Lit(literal) = i.index.as_ref() else {
        return None;
    };
    let Lit::Str(key) = &literal.lit else {
        return None;
    };
    Some((&i.expr, name(key)?))
}

fn lookup(line: &str) -> Option<[String; 2]> {
    let Stmt::Macro(statement) = syn::parse_str(line.trim()).ok()? else {
        return None;
    };
    if !statement.mac.path.is_ident("assert_eq") {
        return None;
    }
    let args = statement
        .mac
        .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
        .ok()?;
    let (parent, field) = index(args.first()?)?;
    let (base, object) = index(parent)?;
    (args.len() == 2 && matches!(base, Expr::Path(_))).then_some([object, field])
}

// Commas inside calls or nested objects stay in their token groups. Drop
// dynamic or duplicate keys and unsupported expressions conservatively.
pub(super) fn entries(group: &Group) -> Option<Vec<(String, Vec<TokenTree>)>> {
    if group.delimiter() != Delimiter::Brace {
        return None;
    }
    let tokens: Vec<_> = group.stream().into_iter().collect();
    let mut entries = Vec::new();
    for row in tokens.split(|token| matches!(token, TokenTree::Punct(p) if p.as_char()==',')) {
        if row.is_empty() {
            continue;
        }
        let [TokenTree::Literal(key), TokenTree::Punct(colon), value @ ..] = row else {
            return None;
        };
        if colon.as_char() != ':' || value.is_empty() || entries.len() >= 32 {
            return None;
        }
        let key = name(&syn::parse_str(&key.to_string()).ok()?)?;
        if entries.iter().any(|(k, _)| k == &key) {
            return None;
        }
        entries.push((key, value.to_vec()));
    }
    Some(entries)
}

struct Objects {
    start: usize,
    end: usize,
    fields: Vec<(String, usize, Vec<String>)>,
}

impl<'ast> Visit<'ast> for Objects {
    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        if !mac.path.segments.last().is_some_and(|p| p.ident == "json") {
            return;
        }
        let mut tokens = mac.tokens.clone().into_iter();
        let (Some(TokenTree::Group(object)), None) = (tokens.next(), tokens.next()) else {
            return;
        };
        if object.span_open().start().line < self.start || object.span_close().end().line > self.end
        {
            return;
        }
        let Some(pairs) = entries(&object) else {
            return;
        };
        for (parent, value) in pairs {
            let [TokenTree::Group(inner)] = value.as_slice() else {
                continue;
            };
            let Some(children) = entries(inner) else {
                continue;
            };
            if (1..=12).contains(&children.len()) {
                self.fields.push((
                    parent,
                    inner.span_open().start().line,
                    children.into_iter().map(|(key, _)| key).collect(),
                ));
            }
        }
    }
}

fn objects(root: &str, path: &str, args: &Value, output: &str) -> Option<Objects> {
    let read = observed_source(args, output)?;
    let [start, end] = read.lines.complete_lines?;
    if read.lines.truncated || !read.body.contains("json!") {
        return None;
    }
    // Parse in the original file context to distinguish a macro from examples
    // in comments or raw strings. Expose only keys inside the exact read.
    let workspace = Path::new(root).canonicalize().ok()?;
    let text = bounded_workspace_text(&workspace, path, 64 * 1024)?;
    if read.file_bytes != text.len()
        || read.lines.file_lines != text.lines().count()
        || !text
            .split_inclusive('\n')
            .skip(start - 1)
            .take(end - start + 1)
            .eq(read.body.split_inclusive('\n'))
    {
        return None;
    }
    let mut objects = Objects {
        start,
        end,
        fields: Vec::new(),
    };
    objects.visit_file(&syn::parse_file(&text).ok()?);
    Some(objects)
}

pub(super) fn attach(
    sites: &mut [Site],
    root: &str,
    id: &str,
    path: &str,
    args: &Value,
    output: &str,
) {
    let Some(objects) = objects(root, path, args, output) else {
        return;
    };
    for site in sites {
        let Some(pair) = site.assertion.as_mut().filter(|a| a.left == "Null") else {
            continue;
        };
        let Some(keys) = site.current_source_line.as_deref().and_then(lookup) else {
            continue;
        };
        let mut candidates = objects
            .fields
            .iter()
            .filter(|(parent, _, _)| parent == &keys[0]);
        let Some((_, line, fields)) = candidates.next() else {
            continue;
        };
        if candidates.next().is_some() || fields.contains(&keys[1]) {
            continue;
        }
        pair.key_difference = Some(Difference {
            asserted_path: keys,
            visible_keys: fields.clone(),
            source: path.to_owned(),
            line: *line,
            read_call_id: id.to_owned(),
        });
    }
}
