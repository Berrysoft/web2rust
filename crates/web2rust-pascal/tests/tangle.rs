//! The parser must accept the complete Tangle-generated Pascal program
//! (records, functions with parameters, multi-dimensional arrays, case
//! statements, labels/gotos, `f^`, and the TeX Live extensions used by
//! Tangle), not only POOLtype.

use std::path::PathBuf;

use web2rust_pascal::*;

fn tangle_source() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/tangle.p");
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}; run `pwsh -File scripts/regenerate-tangle.ps1` first",
            path.display()
        )
    })
}

#[test]
fn parses_generated_tangle_p() {
    let source = tangle_source();
    let program = parse(&source).unwrap_or_else(|error| panic!("{}", error.render(&source)));

    assert_eq!(program.name.name, "tangle");
    assert_eq!(program.name.spelling, "TANGLE");
    let params: Vec<_> = program
        .file_params
        .iter()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(params, ["webfile", "changefile", "pascalfile", "pool"]);

    assert_eq!(program.block.labels.len(), 1);
    assert_eq!(program.block.labels[0].value, 9999);

    // Constants and types carried over from the larger Tangle configuration.
    assert_eq!(program.block.const_decls.len(), 12);
    let names: Vec<_> = program
        .block
        .const_decls
        .iter()
        .map(|decl| decl.name.name.as_str())
        .collect();
    assert!(names.contains(&"defunambiglength"));
    assert!(names.contains(&"bufsize"));
    assert_eq!(program.block.type_decls.len(), 7);
    assert_eq!(
        program.block.type_decls.last().unwrap().name.name,
        "outputstate"
    );
    assert!(matches!(
        program.block.type_decls.last().unwrap().ty.kind,
        TypeKind::Record(_)
    ));

    assert_eq!(program.block.routines.len(), 31);
    let routines: Vec<_> = program
        .block
        .routines
        .iter()
        .map(|routine| routine.name.name.as_str())
        .collect();
    for expected in [
        "error",
        "jumpout",
        "initialize",
        "openinput",
        "inputln",
        "idlookup",
        "modlookup",
        "prefixlookup",
        "getoutput",
        "sendtheoutput",
        "scanrepl",
        "scanmodule",
    ] {
        assert!(routines.contains(&expected), "missing routine {expected}");
    }
    let inputln = program
        .block
        .routines
        .iter()
        .find(|routine| routine.name.name == "inputln")
        .unwrap();
    assert_eq!(inputln.params.len(), 1);
    assert!(inputln.params[0].by_ref);
    assert!(inputln.return_type.is_some());

    // A program-level helper contains the only non-local-style goto in the
    // reference TANGLE, but our change file replaces `jumpout` with halt(1).
    let goto_count = dump_program(&program).matches("goto ").count();
    assert!(
        goto_count > 50,
        "expected many local gotos, found {goto_count}"
    );
}

#[test]
fn compact_tangle_ast_snapshot_is_in_sync() {
    let source = tangle_source();
    let program = parse(&source).unwrap();
    let actual = dump_program(&program);
    let expected = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/tangle.ast"),
    )
    .expect("build/tangle.ast should exist; run `pwsh -File scripts/regenerate-tangle.ps1`");
    assert_eq!(
        actual, expected,
        "build/tangle.ast is out of date; run `pwsh -File scripts/regenerate-tangle.ps1`"
    );
}
