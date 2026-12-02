//! Quote a conditional assigning a measured field from a verified native source read.
//! The input label identifies the comparison. Only a new execution can identify its effect.
use super::{Comparison, OutputComparison, Receipt};
use crate::file_tools::read_range::fresh_full_body;
use proc_macro2::Span;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use syn::{
    visit::{self, Visit},
    Block, Expr, Local, Pat, Stmt,
};

pub(super) const GUIDANCE: &str = "source_branch quotes an observed assignment whose local name matches a measured field. For the labelled input, identify the guard value and what the selected arm contributes. Use any directory_references and the control/variant output to test that interpretation. If the input does not establish the guard value, name the missing observation. When proposing an edit, explain which selection or value changes and predict the public field, then run the original check.";

#[derive(Serialize)]
struct Fragment<'a> {
    line: usize,
    text: &'a str,
}

fn quote(source: &str, first: Span, last: Span) -> Option<Fragment<'_>> {
    let text = source.get(first.byte_range().start..last.byte_range().end)?;
    (!text.is_empty() && text.len() <= 600).then(|| Fragment {
        line: first.start().line,
        text,
    })
}

fn binding(local: &Local) -> Option<&syn::PatIdent> {
    let pat = if let Pat::Type(p) = &local.pat {
        p.pat.as_ref()
    } else {
        &local.pat
    };
    match pat {
        Pat::Ident(id) if id.subpat.is_none() && id.by_ref.is_none() => Some(id),
        _ => None,
    }
}

struct PatternNames(BTreeSet<String>);

impl<'ast> Visit<'ast> for PatternNames {
    fn visit_pat_ident(&mut self, id: &'ast syn::PatIdent) {
        self.0.insert(id.ident.to_string());
        visit::visit_pat_ident(self, id);
    }
}

#[derive(Serialize)]
struct Assignment<'a> {
    field: String,
    when_true: Fragment<'a>,
    when_false: Fragment<'a>,
}

#[derive(Serialize)]
struct Guard<'a> {
    name: String,
    definition: Fragment<'a>,
    assignments: Vec<Assignment<'a>>,
}

struct Branches<'a> {
    source: &'a str,
    comparison: &'a OutputComparison,
    bindings: BTreeMap<String, usize>,
    guards: BTreeMap<usize, Guard<'a>>,
}

impl Branches<'_> {
    fn collect(&mut self, local: &Local, preceding: &[Stmt]) -> Option<()> {
        let binding_name = binding(local)?;
        let field = binding_name.ident.to_string();
        if !self.comparison.fields.contains_key(&field) {
            return None;
        }
        if binding_name.mutability.is_some() {
            return None;
        }
        let Expr::If(choice) = local.init.as_ref()?.expr.as_ref() else {
            return None;
        };
        let Expr::Path(cond) = choice.cond.as_ref() else {
            return None;
        };
        let name = cond.path.get_ident()?;
        let Expr::Block(other) = choice.else_branch.as_ref()?.1.as_ref() else {
            return None;
        };
        // Only a visible, immutable guard in the same block has a definition we can quote.
        let name_str = name.to_string();
        let definition = preceding.iter().rev().find_map(|s| {
            let Stmt::Local(l) = s else { return None };
            let mut names = PatternNames(BTreeSet::new());
            names.visit_pat(&l.pat);
            names.0.contains(&name_str).then_some(l)
        })?;
        if binding(definition)?.mutability.is_some() || definition.init.is_none() {
            return None;
        }
        let decl = quote(
            self.source,
            definition.let_token.span,
            definition.semi_token.span,
        )?;
        let arm = |b: &Block| {
            quote(
                self.source,
                b.brace_token.span.open(),
                b.brace_token.span.close(),
            )
        };
        let assignment = Assignment {
            field,
            when_true: arm(&choice.then_branch)?,
            when_false: arm(&other.block)?,
        };
        self.guards
            .entry(definition.let_token.span.byte_range().start)
            .or_insert_with(|| Guard {
                name: name.to_string(),
                definition: decl,
                assignments: Vec::new(),
            })
            .assignments
            .push(assignment);
        Some(())
    }
}

impl<'ast> Visit<'ast> for Branches<'_> {
    fn visit_pat_ident(&mut self, id: &'ast syn::PatIdent) {
        let name = id.ident.to_string();
        if self.comparison.fields.contains_key(&name) {
            *self.bindings.entry(name).or_default() += 1;
        }
        visit::visit_pat_ident(self, id);
    }

    fn visit_block(&mut self, block: &'ast Block) {
        for (i, s) in block.stmts.iter().enumerate() {
            if let Stmt::Local(local) = s {
                self.collect(local, &block.stmts[..i]);
            }
        }
        visit::visit_block(self, block);
    }
}

fn select<'a>(source: &'a str, comparison: &'a OutputComparison) -> Option<Guard<'a>> {
    let ast = syn::parse_file(source).ok()?;
    let mut branch = Branches {
        source,
        comparison,
        bindings: BTreeMap::new(),
        guards: BTreeMap::new(),
    };
    branch.visit_file(&ast);
    // Prefer a single guard shared by the most measured locals, then the earliest source site.
    let mut best: Option<Guard<'_>> = None;
    for mut guard in branch.guards.into_values() {
        guard
            .assignments
            .retain(|a| branch.bindings.get(&a.field) == Some(&1));
        guard.assignments.truncate(3);
        if guard.assignments.len() > best.as_ref().map_or(0, |b| b.assignments.len()) {
            best = Some(guard);
        }
    }
    best
}

pub(super) fn project(
    task: &[Value],
    results: &[Receipt<'_>],
    root: Option<&str>,
    frame: &Comparison,
    fixture: Option<&Value>,
) -> Option<Value> {
    let root = root?;
    let obs = &frame.observation;
    let input = obs["source_bound_operands"]["capture"]
        .as_str()?
        .lines()
        .find_map(|s| s.strip_prefix("Assertion input label: "))?;
    let fixture = fixture.filter(|f| {
        f["predates_later_work"] == false
            && f["comparison_call_id"] == obs["comparison_call_id"]
            && f["input_label"] == input
    });
    let control;
    let comparison = if let Some(current) = &frame.current {
        current
    } else {
        // This registered probe reproduced the original operands on its control.
        fixture?;
        control = OutputComparison::from_binding(
            obs["comparison_call_id"].as_str()?,
            &obs["source_bound_operands"],
        )?;
        &control
    };
    let contract =
        super::requirement_proof::parse(crate::task_origin::root_user_text(task)).ok()??;
    let check = obs["check"].as_str()?;
    let mut seen = BTreeSet::new();
    let mut end = task.len();
    for receipt in results.iter().rev().take(96) {
        // An uncorrelated tool result can conceal an edit after the read.
        if task[receipt.index + 1..end]
            .iter()
            .any(|m| m["role"] == "tool")
        {
            break;
        }
        end = receipt.index;
        let output = receipt.row["content"].as_str().unwrap_or_default();
        let registered = receipt.call.id == comparison.call_id
            || fixture.is_some_and(|f| f["call_id"] == receipt.call.id);
        if super::file_edit_succeeded(&receipt.call.name, output)
            || (receipt.call.name == "exec"
                && !registered
                && crate::execution_evidence::exec_may_have_run(output)
                && crate::tui::agent::parse_exec_command_from_args(&receipt.call.arguments)
                    .is_none_or(|cmd| {
                        crate::tui::agent::exec_may_mutate_for_evaluation(&cmd, Some(check))
                    }))
        {
            break;
        }
        if receipt.call.name != "read_file" {
            continue;
        }
        let Ok(args) = serde_json::from_str::<Value>(&receipt.call.arguments) else {
            continue;
        };
        let Some(raw) = args["path"].as_str() else {
            continue;
        };
        let Some(path) = crate::task_scope::relative_path(raw, Some(root)) else {
            continue;
        };
        if !path.ends_with(".rs") || !contract.has_source_for_baseline(&path, check) {
            continue;
        }
        let Some(body) = receipt.row["content"]
            .as_str()
            .and_then(|s| fresh_full_body(raw, s))
        else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        if let Some(guard) = select(body, comparison) {
            let mut note = json!({"path":path,"read_call_id":receipt.call.id,"comparison_call_id":comparison.call_id,"input":input,"guard":guard});
            if let Some(fixture) = fixture {
                note["fixture_call_id"] = fixture["call_id"].clone();
            }
            return Some(note);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadowed_guard_and_ambiguous_field_do_not_identify_a_source_route() {
        let measured =
            serde_json::from_value(json!({"call_id":"c","fields":{"n":{"observed":4,"target":7}}}))
                .unwrap();
        for body in [
            "let ok=true; let (ok, _)=(false, 2); let n=if ok { 4 } else {7};",
            "let mut ok=true; let n=if ok {4} else {7};",
            "let ok=true; let n=if ok {4} else {7}; let (n, _)=(1,3);",
        ] {
            assert!(select(&format!("fn f() {{ {body} }}"), &measured).is_none());
        }
    }
}
