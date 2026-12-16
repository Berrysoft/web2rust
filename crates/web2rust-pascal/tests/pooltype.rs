//! Integration test: the parser must accept the real POOLtype output that
//! web2rust is bootstrapping on, not just toy snippets.

use std::path::PathBuf;

use web2rust_pascal::*;

fn pooltype_source() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/pooltype.p");
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}; run `pwsh -File scripts/regenerate-pooltype.ps1` first",
            path.display()
        )
    })
}

#[test]
fn parses_generated_pooltype_p() {
    let source = pooltype_source();
    let program = parse(&source).unwrap_or_else(|error| panic!("{}", error.render(&source)));

    assert_eq!(program.name.name, "pooltype");
    assert_eq!(program.name.spelling, "POOLtype");
    let params: Vec<_> = program
        .file_params
        .iter()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(params, ["poolfile", "output"]);

    // Our minimal change file turns the error paths into calls to the host
    // `fail` primitive, so the real generated program has no goto statements.
    // It still has an (unused) label 9999, which the parser must preserve.
    assert_eq!(program.block.labels.len(), 1);
    assert_eq!(program.block.labels[0].value, 9999);

    let type_names: Vec<_> = program
        .block
        .type_decls
        .iter()
        .map(|decl| decl.name.name.as_str())
        .collect();
    assert_eq!(type_names, ["asciicode"]);

    let var_names: Vec<_> = program
        .block
        .var_decls
        .iter()
        .flat_map(|decl| decl.names.iter().map(|name| name.name.as_str()))
        .collect();
    assert_eq!(
        var_names,
        [
            "xord", "xchr", "k", "l", "m", "n", "s", "count", "poolfile", "xsum"
        ]
    );

    assert_eq!(program.block.routines.len(), 1);
    assert_eq!(program.block.routines[0].name.name, "initialize");
    assert_eq!(program.block.routines[0].block.var_decls.len(), 1);
    assert_eq!(
        program.block.routines[0].block.var_decls[0].names[0].name,
        "i"
    );

    fn count_calls(statements: &[Stmt], name: &str) -> usize {
        statements
            .iter()
            .map(|stmt| match &stmt.kind {
                StmtKind::Compound(body) => count_calls(body, name),
                StmtKind::Call(call) if call.name.name == name => 1,
                StmtKind::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    count_calls(std::slice::from_ref(then_branch.as_ref()), name)
                        + else_branch
                            .as_deref()
                            .map_or(0, |branch| count_calls(std::slice::from_ref(branch), name))
                }
                StmtKind::For { body, .. } | StmtKind::While { body, .. } => {
                    count_calls(std::slice::from_ref(body.as_ref()), name)
                }
                StmtKind::Repeat { body, .. } => count_calls(body, name),
                StmtKind::Labeled { statement, .. } => {
                    count_calls(std::slice::from_ref(statement.as_ref()), name)
                }
                _ => 0,
            })
            .sum()
    }

    fn count_gotos(statements: &[Stmt]) -> usize {
        statements
            .iter()
            .map(|stmt| match &stmt.kind {
                StmtKind::Goto(_) => 1,
                StmtKind::Compound(body) | StmtKind::Repeat { body, .. } => count_gotos(body),
                StmtKind::If {
                    then_branch,
                    else_branch,
                    ..
                } => {
                    count_gotos(std::slice::from_ref(then_branch.as_ref()))
                        + else_branch
                            .as_deref()
                            .map_or(0, |branch| count_gotos(std::slice::from_ref(branch)))
                }
                StmtKind::For { body, .. } | StmtKind::While { body, .. } => {
                    count_gotos(std::slice::from_ref(body.as_ref()))
                }
                StmtKind::Labeled { statement, .. } => {
                    count_gotos(std::slice::from_ref(statement.as_ref()))
                }
                _ => 0,
            })
            .sum()
    }

    assert_eq!(count_calls(&program.block.body, "fail"), 5);
    assert_eq!(count_gotos(&program.block.body), 0);
}

#[test]
fn compact_ast_snapshot_is_in_sync() {
    let source = pooltype_source();
    let program = parse(&source).unwrap();
    let actual = dump_program(&program);
    let expected = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/pooltype.ast"),
    )
    .expect("build/pooltype.ast should exist; run `pwsh -File scripts/regenerate-pooltype.ps1`");
    assert_eq!(
        actual, expected,
        "build/pooltype.ast is out of date; run `pwsh -File scripts/regenerate-pooltype.ps1`"
    );
}

#[test]
fn raw_tangle_output_with_goto_also_parses() {
    // A miniature version of what unmodified Knuth POOLtype emits: the
    // `abort` macro expands to a non-local goto to label 9999.  The first
    // milestone keeps labels and goto in the AST even though our own change
    // file removes all reachable gotos.
    let source = br#"
        {2:}program P(output);label 9999;var x:integer;
        begin
          if x = 0 then goto 9999;
          9999:end.
    "#;
    let program = parse(source).unwrap();
    assert_eq!(program.block.labels[0].value, 9999);
    let StmtKind::If { then_branch, .. } = &program.block.body[0].kind else {
        panic!("expected if");
    };
    assert!(matches!(
        then_branch.kind,
        StmtKind::Goto(Label { value: 9999, .. })
    ));
}
