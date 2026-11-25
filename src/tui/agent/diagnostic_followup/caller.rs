//! Locate a guarded error arm in the same Rust revision as an ineffective edit.
//! The syntax supplies a read location, not a claim about runtime control flow.
use super::reported_subtests::UnchangedAfterPatch;
use crate::file_tools::{edit_preview, read_range::bounded_workspace_text};
use crate::tui::agent::{
    recovery_focus::correlated_results,
    verification::{fmt_hash, hash_text},
};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};
use syn::{
    visit::{self, Visit},
    Expr, ExprCall, ExprMatch, ExprTry, Item, ItemFn, Pat,
};

#[derive(Debug, Serialize)]
pub(super) struct Caller {
    edited_function: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    via: Option<String>,
    caller: String,
    call_line: usize,
    error_arm_line: usize,
    error_arm: String,
    read_file: Value,
}

impl UnchangedAfterPatch {
    pub(super) fn include_caller(&mut self, messages: &[Value], root: &Path) {
        let Some((call, result)) = correlated_results(messages)
            .filter(|(c, _)| c.id == self.patch_call_id)
            .last()
        else {
            return;
        };
        let Some(output) = result["content"].as_str() else {
            return;
        };
        let Some(hash) = output
            .lines()
            .filter_map(|line| {
                line.strip_prefix("[hash] before=")
                    .and_then(|s| s.split_once(" after="))
            })
            .map(|(_, after)| after)
            .next()
        else {
            return;
        };
        if !self.path.ends_with(".rs") {
            return;
        }
        let Some(source) = bounded_workspace_text(root, &self.path, 96 * 1024) else {
            return;
        };
        if fmt_hash(hash_text(&source)) != hash {
            return;
        }
        let Ok(args) = serde_json::from_str::<Value>(&call.arguments) else {
            return;
        };
        let lines = match call.name.as_str() {
            "patch_file" => args["replace"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .and_then(|s| {
                    let offset = unique_offset(&source, s)?;
                    let line = source[..offset].bytes().filter(|b| *b == b'\n').count() + 1;
                    Some((line, line + s.lines().count().saturating_sub(1)))
                }),
            "apply_diff" => args["diff"]
                .as_str()
                .and_then(|s| edit_preview::changed_lines_after_diff(&source, s)),
            _ => None,
        };
        if let Some(lines) = lines {
            self.caller = locate(&source, &self.path, lines);
        }
    }
}

fn unique_offset(haystack: &str, needle: &str) -> Option<usize> {
    let mut matches = haystack.match_indices(needle);
    let (offset, _) = matches.next()?;
    matches.next().is_none().then_some(offset)
}

fn direct_name(call: &ExprCall) -> Option<String> {
    let Expr::Path(p) = call.func.as_ref() else {
        return None;
    };
    p.path.get_ident().map(ToString::to_string)
}

#[derive(Default)]
struct Uses<'ast> {
    propagated: BTreeSet<String>,
    matches: Vec<(&'ast ExprMatch, String, &'ast syn::Arm)>,
}

impl<'ast> Visit<'ast> for Uses<'ast> {
    // A nested item has its own function scope.
    fn visit_item(&mut self, _: &'ast Item) {}
    fn visit_expr_try(&mut self, e: &'ast ExprTry) {
        if let Expr::Call(call) = e.expr.as_ref() {
            if let Some(name) = direct_name(call) {
                self.propagated.insert(name);
            }
        }
        visit::visit_expr_try(self, e);
    }
    fn visit_expr_match(&mut self, expr: &'ast ExprMatch) {
        if let Expr::Call(call) = expr.expr.as_ref() {
            if let Some(name) = direct_name(call) {
                for arm in &expr.arms {
                    if let Pat::TupleStruct(pat) = &arm.pat {
                        if arm.guard.is_some()
                            && pat.path.segments.last().is_some_and(|s| s.ident == "Err")
                        {
                            self.matches.push((expr, name.clone(), arm));
                        }
                    }
                }
            }
        }
        visit::visit_expr_match(self, expr);
    }
}

fn locate(source: &str, path: &str, changed: (usize, usize)) -> Option<Caller> {
    let file = syn::parse_file(source).ok()?;
    let functions: Vec<&ItemFn> = file
        .items
        .iter()
        .filter_map(|i| if let Item::Fn(f) = i { Some(f) } else { None })
        .collect();
    let edited = functions
        .iter()
        .find(|f| {
            f.sig.fn_token.span.start().line <= changed.0
                && changed.1 <= f.block.brace_token.span.close().end().line
        })?
        .sig
        .ident
        .to_string();
    let mut names = BTreeSet::new();
    let mut uses = Vec::new();
    let mut wrappers = BTreeSet::new();
    for f in functions {
        let name = f.sig.ident.to_string();
        if !names.insert(name.clone()) {
            return None;
        }
        let mut u = Uses::default();
        u.visit_block(&f.block);
        if u.propagated.contains(&edited) {
            wrappers.insert(name.clone());
        }
        uses.push((name, u));
    }
    let mut candidate = None;
    for (owner, u) in uses {
        for (expr, called, arm) in u.matches {
            if owner == edited || (called != edited && !wrappers.contains(&called)) {
                continue;
            }
            if candidate.is_some() {
                return None;
            }
            let Pat::TupleStruct(pat) = &arm.pat else {
                continue;
            };
            let line = pat.path.segments.first()?.ident.span().start().line;
            let end = arm.fat_arrow_token.spans[1].end().line;
            let arm_text = source
                .lines()
                .skip(line.checked_sub(1)?)
                .take(end.checked_sub(line)? + 1)
                .collect::<Vec<_>>()
                .join("\n");
            if arm_text.len() > 420 || arm_text.is_empty() {
                return None;
            }
            candidate = Some(Caller {
                edited_function: edited.clone(),
                via: (called != edited).then_some(called),
                caller: owner.clone(),
                call_line: expr.match_token.span.start().line,
                error_arm_line: line,
                error_arm: arm_text.trim().to_owned(),
                read_file: serde_json::json!({"path":path,"start_line":line.saturating_sub(2).max(1),"end_line":(end+10).min(source.lines().count())}),
            });
        }
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;
    const SOURCE:&str="fn checked() -> Result<u8,E> { check() }\nfn load() -> Result<u8,E> { checked()?; get() }\nfn report() {\nmatch load() {\n    Ok(v) => show(v),\n    Err(e) if absent() => unknown(),\n    Err(e) => fail(e),\n}\n}\n";
    #[test]
    fn follows_one_propagating_wrapper_to_an_unambiguous_guarded_arm() {
        let c = locate(SOURCE, "src/example.rs", (1, 1)).unwrap();
        assert_eq!(
            (
                c.edited_function.as_str(),
                c.via.as_deref(),
                c.caller.as_str(),
                c.call_line,
                c.error_arm_line
            ),
            ("checked", Some("load"), "report", 4, 6)
        );
        assert!(c.error_arm.contains("if absent()"));
        assert_eq!(locate(SOURCE, "file.rs", (2, 2)).unwrap().via, None);
        for source in [
            SOURCE.replace("checked()?", "unrelated()?"),
            SOURCE.replace(" if absent()", ""),
            format!("{SOURCE}fn other(){{match load(){{Err(e) if b()=>x(),_=>y()}}}}"),
        ] {
            assert!(locate(&source, "file.rs", (1, 1)).is_none());
        }
    }
}
