//! A repeated fixture can exercise only one side of a flag. Locate the other
//! case syntactically. This does not establish that either input is valid,
//! reached the assertion, or should change the outcome.
use super::json_keys;
use proc_macro2::{Delimiter, Group, TokenTree};
use serde::Serialize;
use syn::{Expr, FnArg, Item, Lit, Pat, Stmt, Type};

#[derive(Debug, Serialize)]
pub(super) struct Control {
    row_lines: [usize; 2],
    field: String,
    value: bool,
    held_fields: Vec<String>,
}

// Require two identical, direct, all-literal calls. Never echo their values
// (other than the flag), build a command, or evaluate a fixture helper.
pub(super) fn project(file: &syn::File, array: &Group) -> Option<Control> {
    let calls = syn::parse2::<syn::ExprArray>(TokenTree::Group(array.clone()).into()).ok()?;
    let mut elems = calls.elems.iter();
    let (Some(Expr::Call(a)), Some(Expr::Call(b)), None) =
        (elems.next(), elems.next(), elems.next())
    else {
        return None;
    };
    let (Expr::Path(first), Expr::Path(second)) = (&*a.func, &*b.func) else {
        return None;
    };
    let name = first.path.get_ident()?;
    let lines = [
        name.span().start().line,
        second.path.get_ident()?.span().start().line,
    ];
    if !second.path.is_ident(name)
        || lines[0] >= lines[1]
        || !a.attrs.is_empty()
        || !b.attrs.is_empty()
        || !(2..=8).contains(&a.args.len())
        || a.args.len() != b.args.len()
    {
        return None;
    }
    let mut flag = None;
    for (i, (x, y)) in a.args.iter().zip(&b.args).enumerate() {
        let (Expr::Lit(x), Expr::Lit(y)) = (x, y) else {
            return None;
        };
        if !x.attrs.is_empty() || !y.attrs.is_empty() {
            return None;
        }
        match (&x.lit, &y.lit) {
            (Lit::Bool(p), Lit::Bool(q)) if p.value == q.value && flag.is_none() => {
                flag = Some((i, p.value))
            }
            (Lit::Str(p), Lit::Str(q)) if p.value() == q.value() => (),
            (Lit::Int(p), Lit::Int(q)) if p.token().to_string() == q.token().to_string() => (),
            _ => return None,
        }
    }
    let (position, value) = flag?;
    let mut defs = file.items.iter().filter_map(|item| match item {
        Item::Fn(f) if f.sig.ident == *name => Some(f),
        _ => None,
    });
    let helper = defs.next()?;
    if defs.next().is_some() || !helper.attrs.is_empty() || helper.sig.inputs.len() != a.args.len()
    {
        return None;
    }
    let FnArg::Typed(arg) = &helper.sig.inputs[position] else {
        return None;
    };
    let (Pat::Ident(binding), Type::Path(ty)) = (&*arg.pat, &*arg.ty) else {
        return None;
    };
    if !ty.path.is_ident("bool") || !arg.attrs.is_empty() || binding.subpat.is_some() {
        return None;
    }
    let [Stmt::Expr(Expr::Macro(expr), None)] = helper.block.stmts.as_slice() else {
        return None;
    };
    let mac = &expr.mac;
    if !expr.attrs.is_empty()
        || !(mac.path.is_ident("json")
            || (mac.path.segments.len() == 2
                && mac.path.segments[0].ident == "serde_json"
                && mac.path.segments[1].ident == "json"))
    {
        return None;
    }
    let mut tokens = mac.tokens.clone().into_iter();
    let (Some(TokenTree::Group(object)), None) = (tokens.next(), tokens.next()) else {
        return None;
    };
    if object.delimiter() != Delimiter::Brace {
        return None;
    }
    let mut field = None;
    let mut held_fields = Vec::new();
    for (key, tokens) in json_keys::entries(&object)? {
        match tokens.as_slice() {
            [TokenTree::Ident(id)] if id == &binding.ident && field.is_none() => field = Some(key),
            [TokenTree::Ident(id)]
                if id != &binding.ident
                    && (id == "true"
                        || id == "false"
                        || id == "null"
                        || helper.sig.inputs.iter().any(|arg| {
                            matches!(arg,
                    FnArg::Typed(p) if matches!(&*p.pat, Pat::Ident(i) if i.ident == *id))
                        })) =>
            {
                held_fields.push(key)
            }
            [TokenTree::Literal(_)] => held_fields.push(key),
            [TokenTree::Group(g)]
                if matches!(g.delimiter(), Delimiter::Brace | Delimiter::Bracket)
                    && g.stream().is_empty() =>
            {
                held_fields.push(key)
            }
            _ => return None,
        }
    }
    if held_fields.is_empty() || held_fields.len() > 8 {
        return None;
    }
    Some(Control {
        row_lines: lines,
        field: field?,
        value,
        held_fields,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const TEXT: &str = r#"
fn sample(key: &str, n: u64, ok: bool) -> Value {
    json!({"key":key, "live":ok, "size":n, "reason":"fixed", "data":{}})
}
"#;
    const ROWS: &str = r#"[
    sample("private-key", 1, true),
    sample("private-key", 1, true),
]"#;
    fn check(text: &str, rows: &str) -> serde_json::Value {
        let TokenTree::Group(array) = rows
            .parse::<proc_macro2::TokenStream>()
            .unwrap()
            .into_iter()
            .next()
            .unwrap()
        else {
            panic!()
        };
        json!(project(&syn::parse_file(text).unwrap(), &array))
    }

    #[test]
    fn only_a_single_direct_flag_is_varied_without_echoing_fixture_contents() {
        let mut expected = json!({"field":"live","value":true,"row_lines":[2,3],"held_fields":["key","size","reason","data"]});
        assert_eq!(check(TEXT, ROWS), expected);
        expected["value"] = json!(false);
        assert_eq!(
            check(
                &TEXT.replace("json!", "serde_json::json!"),
                &ROWS.replace("true", "false")
            ),
            expected
        );
        for rows in [
            ROWS.replacen("true", "false", 1),
            ROWS.replacen("private-key", "x", 1),
            ROWS.replacen("sample", "other", 1),
            ROWS.replace("1,", "false,"),
            ROWS.replace("1,", "f(),"),
            ROWS.replace("true", "flag"),
            ROWS.replace('\n', ""),
            ROWS.replace(']', "sample(\"private-key\", 1, true)]"),
        ] {
            assert!(check(TEXT, &rows).is_null(), "{rows}");
        }
        for text in [
            TEXT.replace(":ok", ":!ok"),
            TEXT.replace(":n", ":ok"),
            TEXT.replace(":n", ":other"),
            TEXT.replace(":{}", ":{\"copy\":ok}"),
            TEXT.replace("bool", "u8"),
            TEXT.replace("live", "key"),
            TEXT.replace("sample", "other"),
            TEXT.repeat(2),
            TEXT.replace("json!", "let ok = true; json!"),
        ] {
            assert!(check(&text, ROWS).is_null(), "{text}");
        }
    }
}
