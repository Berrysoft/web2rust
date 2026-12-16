//! WEAVE's generated Pascal is larger than Tangle's and adds forward
//! declarations, packed arrays of records, functions with several
//! parameters, and recursion.  The parser must accept it completely.

use std::path::PathBuf;

use web2rust_pascal::*;

fn weave_source() -> Vec<u8> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/weave.p");
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "cannot read {}: {error}; run `pwsh -File scripts/regenerate-weave.ps1` first",
            path.display()
        )
    })
}

#[test]
fn parses_generated_weave_p() {
    let source = weave_source();
    let program = parse(&source).unwrap_or_else(|error| panic!("{}", error.render(&source)));

    assert_eq!(program.name.name, "weave");
    assert_eq!(program.name.spelling, "WEAVE");
    let params: Vec<_> = program
        .file_params
        .iter()
        .map(|name| name.name.as_str())
        .collect();
    assert_eq!(params, ["webfile", "changefile", "texfile"]);

    assert_eq!(program.block.labels.len(), 1);
    assert_eq!(program.block.labels[0].value, 9999);

    assert_eq!(program.block.const_decls.len(), 13);
    let constants: Vec<_> = program
        .block
        .const_decls
        .iter()
        .map(|decl| decl.name.name.as_str())
        .collect();
    for expected in [
        "maxbytes",
        "maxmodules",
        "longestname",
        "longbufsize",
        "maxscraps",
        "stacksize",
    ] {
        assert!(constants.contains(&expected), "missing constant {expected}");
    }
    assert_eq!(program.block.type_decls.len(), 9);
    let outputstate = program
        .block
        .type_decls
        .iter()
        .find(|decl| decl.name.name == "outputstate")
        .unwrap();
    match &outputstate.ty.kind {
        TypeKind::Record(fields) => {
            let names: Vec<_> = fields
                .iter()
                .flat_map(|field| field.names.iter().map(|name| name.name.as_str()))
                .collect();
            assert_eq!(names, ["endfield", "tokfield", "modefield"]);
        }
        other => panic!("outputstate should be a record, got {other:?}"),
    }

    // Raw WEAVE mutually recurses through a forward-declared `makeoutput`.
    let routines: Vec<_> = program
        .block
        .routines
        .iter()
        .map(|routine| routine.name.name.as_str())
        .collect();
    assert_eq!(routines.len(), 56);
    for expected in [
        "error",
        "jumpout",
        "initialize",
        "openinput",
        "inputln",
        "getnext",
        "pascalparse",
        "getoutput",
        "makeoutput",
        "outputpascal",
        "phasei",
        "phaseii",
    ] {
        assert!(routines.contains(&expected), "missing routine {expected}");
    }
    let forward_count = program
        .block
        .routines
        .iter()
        .filter(|routine| routine.is_forward)
        .count();
    assert_eq!(forward_count, 1);
    let makeoutput_impls = program
        .block
        .routines
        .iter()
        .filter(|routine| routine.name.name == "makeoutput" && !routine.is_forward)
        .count();
    assert_eq!(makeoutput_impls, 1);

    let inputln = program
        .block
        .routines
        .iter()
        .find(|routine| routine.name.name == "inputln")
        .unwrap();
    assert_eq!(inputln.params.len(), 1);
    assert!(inputln.params[0].by_ref);
    assert!(inputln.return_type.is_some());

    let goto_count = dump_program(&program).matches("goto ").count();
    assert!(
        goto_count > 80,
        "expected many local gotos, found {goto_count}"
    );
}

#[test]
fn compact_weave_ast_snapshot_is_in_sync() {
    let source = weave_source();
    let program = parse(&source).unwrap();
    let actual = dump_program(&program);
    let expected = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../build/weave.ast"),
    )
    .expect("build/weave.ast should exist; run `pwsh -File scripts/regenerate-weave.ps1`");
    assert_eq!(
        actual, expected,
        "build/weave.ast is out of date; run `pwsh -File scripts/regenerate-weave.ps1`"
    );
}
