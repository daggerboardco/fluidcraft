use super::*;
use std::collections::BTreeSet;

fn case_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let case = crate::test_dirs::tempdir().unwrap();
    for (name, text) in files {
        let path = case.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    case
}

fn whats(scan: &Scan) -> Vec<(String, usize, String)> {
    scan.code
        .iter()
        .map(|c| {
            (
                c.file.display().to_string(),
                c.line,
                c.what.split(':').next().unwrap().to_owned(),
            )
        })
        .collect()
}

const HEADER: &str = "FoamFile\n{\n    version 2.0;\n    format ascii;\n    class dictionary;\n    location \"system\";\n}\n";

#[test]
fn a_generated_case_is_clean() {
    // What Fluidcraft writes: #includeEtc of an installation file,
    // #includeFunc, quoted words, a relative surface name.
    let case = case_with(&[
        ("system/controlDict", &format!("{HEADER}application foamRun;\nfunctions\n{{\n    #includeFunc yPlus\n}}\n")),
        ("system/snappyHexMeshDict", &format!("{HEADER}geometry {{ pipe {{ type triSurfaceMesh; file \"pipe.stl\"; }} }}\nmeshQualityControls\n{{\n    #includeEtc \"caseDicts/mesh/generation/meshQualityDict\"\n}}\n")),
        ("0/U", &format!("{HEADER}internalField uniform (0 0 0);\nboundaryField {{ inlet {{ type fixedValue; value uniform (0 0 1); }} }}\n")),
        ("constant/polyMesh/points", "1000000\n(\n(0 0 0)\n)\n"),
    ]);
    let found = scan(case.path()).unwrap();
    assert!(found.is_clean(), "{found:?}");
}

#[tokio::test]
async fn the_box_baseline_case_fluidcraft_writes_is_clean() {
    let root = crate::test_dirs::tempdir().unwrap();
    let case = root.path().join("case");
    crate::of::create_case(&case, false).await.unwrap();
    let found = scan(&case).unwrap();
    assert!(found.is_clean(), "{found:?}");
}

#[test]
fn each_kind_of_code_is_found_with_its_file_and_line() {
    let case = case_with(&[
        (
            "system/controlDict",
            "application foamRun;\nlibs (\"libmyBCs.so\");\nfunctions\n{\n    run { type systemCall; executeCalls (\"rm -rf x\"); }\n}\n",
        ),
        (
            "0/U",
            "boundaryField\n{\n    inlet\n    {\n        type codedFixedValue;\n        name ramp;\n        code\n        #{\n            operator==(vector(1, 0, 0));\n        #};\n    }\n}\n",
        ),
        ("system/blockMeshDict", "scale #calc \"1.0/1000\";\nvertices #codeStream\n{\n    code #{ os << 1; #};\n};\n"),
        ("constant/fvModels", "heat { type coded; }\n"),
    ]);
    let found = scan(case.path()).unwrap();
    assert_eq!(
        whats(&found),
        [
            ("0/U".into(), 5, "type codedFixedValue".into()),
            ("0/U".into(), 7, "code".into()),
            ("0/U".into(), 8, "A code block (#{ … #})".into()),
            ("constant/fvModels".into(), 1, "type coded".into()),
            ("system/blockMeshDict".into(), 1, "#calc".into()),
            ("system/blockMeshDict".into(), 2, "#codeStream".into()),
            ("system/blockMeshDict".into(), 4, "code".into()),
            (
                "system/blockMeshDict".into(),
                4,
                "A code block (#{ … #})".into()
            ),
            ("system/controlDict".into(), 2, "libs".into()),
            ("system/controlDict".into(), 5, "type systemCall".into()),
        ]
    );
    assert_eq!(found.code[0].snippet, "type codedFixedValue;");
    // The C++ inside the block is not read as entries.
    assert!(found.outside.is_empty(), "{:?}", found.outside);
}

#[test]
fn comments_hide_nothing_and_flag_nothing() {
    let case = case_with(&[(
        "system/controlDict",
        "// libs (\"commented.so\");\n/* #codeStream\n   type codedFixedValue; */\napplication foamRun; // #calc\nlibs (\"real.so\"); /* trailing */\n",
    )]);
    let found = scan(case.path()).unwrap();
    assert_eq!(
        whats(&found),
        [("system/controlDict".into(), 5, "libs".into())]
    );
}

#[test]
fn includes_and_file_names_that_leave_the_case_are_found() {
    let case = case_with(&[
        (
            "system/controlDict",
            "#include \"../../shared/settings\"\n#include \"$FOAM_CASE/system/inside\"\n#include \"inside\"\n#includeIfPresent \"/etc/elsewhere\"\n#include \"$HOME/x\"\n#includeEtc \"caseDicts/setConstraintTypes\"\n#includeEtc \"../../escape\"\n",
        ),
        ("0/U", "inlet { type uniformFixedValue; uniformValue table file \"/data/profile.csv\"; }\nwall { file \"constant/boundaryData/wall\"; }\n"),
    ]);
    let found = scan(case.path()).unwrap();
    let root = normalize(case.path());
    let targets: Vec<_> = found
        .outside
        .iter()
        .map(|o| {
            (
                o.file.display().to_string(),
                o.line,
                o.target.clone(),
                o.resolved.clone(),
            )
        })
        .collect();
    assert_eq!(
        targets,
        [
            (
                "0/U".into(),
                1,
                "/data/profile.csv".into(),
                Some(PathBuf::from("/data/profile.csv"))
            ),
            (
                "system/controlDict".into(),
                1,
                "../../shared/settings".into(),
                Some(root.parent().unwrap().join("shared/settings"))
            ),
            (
                "system/controlDict".into(),
                4,
                "/etc/elsewhere".into(),
                Some(PathBuf::from("/etc/elsewhere"))
            ),
            ("system/controlDict".into(), 5, "$HOME/x".into(), None),
            ("system/controlDict".into(), 7, "../../escape".into(), None),
        ]
    );
    assert!(found.code.is_empty());
}

#[test]
fn a_relative_include_resolves_from_its_own_file() {
    // ../constant/x from system/ stays inside; ../../x leaves.
    let case = case_with(&[(
        "system/fvSolution",
        "#include \"../constant/x\"\n#include \"../../x\"\n",
    )]);
    let found = scan(case.path()).unwrap();
    assert_eq!(found.outside.len(), 1);
    assert_eq!(found.outside[0].line, 2);
}

#[cfg(unix)]
#[test]
fn links_are_findings_and_never_followed() {
    let elsewhere = case_with(&[("secret/U", "type codedFixedValue;\n")]);
    let case = case_with(&[("system/controlDict", "application foamRun;\n")]);
    std::os::unix::fs::symlink(elsewhere.path().join("secret"), case.path().join("0")).unwrap();
    std::os::unix::fs::symlink("controlDict", case.path().join("system/inside-link")).unwrap();
    let found = scan(case.path()).unwrap();
    // The link out is reported; the code behind it is not read. Every link,
    // inside or out, is a file not checked, so it is asked about.
    assert!(found.code.is_empty());
    let links: Vec<_> = found.unchecked.iter().map(|(f, _)| f.clone()).collect();
    assert_eq!(
        links,
        [PathBuf::from("0"), PathBuf::from("system/inside-link")]
    );
    assert_eq!(found.outside.len(), 1, "{:?}", found.outside);
    assert_eq!(found.outside[0].file, PathBuf::from("0"));
    assert_eq!(found.outside[0].line, 0);
    assert_eq!(
        found.outside[0].resolved.as_deref(),
        Some(elsewhere.path().join("secret").as_path())
    );
    // A case folder that is itself a link is refused.
    let link = elsewhere.path().join("case-link");
    std::os::unix::fs::symlink(case.path(), &link).unwrap();
    assert!(scan(&link).is_err());
}

#[test]
fn every_file_in_the_case_is_scanned() {
    // OpenFOAM reads any of these when told to (startFrom, #include, a
    // surface or table file, a decomposed run), so all are checked.
    let code = "inlet { type codedFixedValue; }\n";
    let case = case_with(&[
        ("system/blockMeshDict.orig", "x #calc \"1+1\";\n"),
        ("0.orig/U", code),
        ("0/U", "inlet { type fixedValue; }\n"),
        ("0.5/U", code),
        ("1/U", "ok;\n"),
        ("postProcessing/x", code),
        ("processor0/0/U", code),
        ("constant/triSurface/pipe.stl", code),
        (
            "constant/polyMesh/points",
            "FoamFile { #calc \"1\"; }\n(\n(0 0 0)\n)\n",
        ),
        (".hidden", code),
        ("top", code),
    ]);
    let found = scan(case.path()).unwrap();
    let files: BTreeSet<String> = found
        .code
        .iter()
        .map(|c| c.file.display().to_string())
        .collect();
    let expected: BTreeSet<String> = [
        ".hidden",
        "0.5/U",
        "0.orig/U",
        "constant/polyMesh/points",
        "constant/triSurface/pipe.stl",
        "postProcessing/x",
        "processor0/0/U",
        "system/blockMeshDict.orig",
        "top",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    assert_eq!(files, expected);
}

#[test]
fn logs_scripts_and_binary_surfaces_are_read_only_when_included() {
    let mut binary = b"solid\0".to_vec();
    binary.extend_from_slice(b" x #calc \"1\";\n");
    let case = case_with(&[
        ("Allrun", "#!/bin/sh\n. $WM_PROJECT_DIR/bin/tools/RunFunctions\nrunApplication blockMesh\n"),
        ("log.foamRun", "From function x\n    in file \"/usr/src/openfoam/x.C\" at line 1\ntype codedFixedValue;\n"),
    ]);
    std::fs::create_dir_all(case.path().join("constant/geometry")).unwrap();
    std::fs::write(case.path().join("constant/geometry/part.stl"), &binary).unwrap();
    assert!(scan(case.path()).unwrap().is_clean());
    // Included, each is read like any case file.
    std::fs::create_dir_all(case.path().join("system")).unwrap();
    std::fs::write(
        case.path().join("system/controlDict"),
        "#include \"$FOAM_CASE/log.foamRun\"\n#include \"../constant/geometry/part.stl\"\n#includeIfPresent \"<case>/Allrun\"\n",
    )
    .unwrap();
    let found = scan(case.path()).unwrap();
    let files: BTreeSet<String> = found
        .code
        .iter()
        .map(|c| c.file.display().to_string())
        .collect();
    assert_eq!(
        files,
        ["Allrun", "constant/geometry/part.stl", "log.foamRun"]
            .into_iter()
            .map(String::from)
            .collect()
    );
}

#[test]
fn a_file_too_large_is_listed_as_not_checked() {
    let case = case_with(&[("system/controlDict", "application foamRun;\n")]);
    let big = std::fs::File::create(case.path().join("system/huge")).unwrap();
    big.set_len(MAX_FILE_BYTES + 1).unwrap();
    let found = scan(case.path()).unwrap();
    assert_eq!(found.unchecked.len(), 1);
    assert_eq!(found.unchecked[0].0, PathBuf::from("system/huge"));
    assert!(found.unchecked[0].1.starts_with("larger than 256 MiB"));
    assert!(!found.is_clean());
}

fn sample() -> Scan {
    Scan {
        code: vec![Code {
            file: "0/U".into(),
            line: 1,
            what: "type codedFixedValue: …".into(),
            snippet: "type codedFixedValue;".into(),
            libraries: Vec::new(),
        }],
        outside: vec![
            Outside {
                file: "system/controlDict".into(),
                line: 1,
                target: "/shared/a".into(),
                resolved: Some("/shared/a".into()),
            },
            Outside {
                file: "system/controlDict".into(),
                line: 2,
                target: "$HOME/b".into(),
                resolved: None,
            },
        ],
        unchecked: vec![("system/huge".into(), "larger than 64 MiB".into())],
        prebuilt: Vec::new(),
    }
}

const HERE: Origin = Origin {
    created: true,
    signed: false,
};
const ELSEWHERE: Origin = Origin {
    created: false,
    signed: false,
};

#[test]
fn the_settings_decide_what_is_asked() {
    let none = Default::default();
    let scan = sample();
    let shared = [PathBuf::from("/shared")];
    // Defaults: ask about all of it.
    let d = decide(&scan, CodePolicy::Ask, OutsidePolicy::Ask, &[], HERE, &none);
    assert!(d.ask() && !d.run());
    assert_eq!(
        (d.ask_code.len(), d.ask_outside.len(), d.unchecked.len()),
        (1, 2, 1)
    );
    // Code in a case created here runs; elsewhere it is asked about.
    let d = decide(
        &scan,
        CodePolicy::AllowCreated,
        OutsidePolicy::Allow,
        &[],
        HERE,
        &none,
    );
    assert!(d.run(), "{d:?}");
    let d = decide(
        &scan,
        CodePolicy::AllowCreated,
        OutsidePolicy::Allow,
        &[],
        ELSEWHERE,
        &none,
    );
    assert_eq!((d.ask_code.len(), d.unchecked.len()), (1, 1));
    // Always: also signed cases; an unsigned case from elsewhere still asks.
    let signed = Origin {
        created: false,
        signed: true,
    };
    assert!(decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::Allow,
        &[],
        signed,
        &none
    )
    .run());
    assert!(!decide(
        &scan,
        CodePolicy::AllowCreated,
        OutsidePolicy::Allow,
        &[],
        signed,
        &none
    )
    .run());
    let d = decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::Allow,
        &[],
        ELSEWHERE,
        &none,
    );
    assert_eq!((d.ask_code.len(), d.unchecked.len()), (1, 1));
    // An allowed folder stops the question for what leads into it.
    let d = decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::Ask,
        &shared,
        HERE,
        &none,
    );
    assert_eq!(d.ask_outside.len(), 1);
    assert_eq!(d.ask_outside[0].target, "$HOME/b");
    // Only allowed folders: anything else is refused, not asked.
    let d = decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::AllowedFolders,
        &shared,
        HERE,
        &none,
    );
    assert!(!d.ask() && !d.run());
    assert_eq!(d.refused.len(), 1);
    // A relative "allowed folder" (a hand-edited file) allows nothing.
    let d = decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::Ask,
        &[PathBuf::from("shared")],
        HERE,
        &none,
    );
    assert_eq!(d.ask_outside.len(), 2);
    // A folder that only starts with the same letters is another folder.
    let d = decide(
        &scan,
        CodePolicy::Always,
        OutsidePolicy::Ask,
        &[PathBuf::from("/sha")],
        HERE,
        &none,
    );
    assert_eq!(d.ask_outside.len(), 2);
}

#[test]
fn always_allow_adds_the_folder_the_reference_leads_into() {
    let dir = crate::test_dirs::tempdir().unwrap();
    let file = Outside {
        file: "system/controlDict".into(),
        line: 1,
        target: "x".into(),
        resolved: Some(dir.path().join("settings")),
    };
    assert_eq!(folder_to_allow(&file).as_deref(), Some(dir.path()));
    let folder = Outside {
        resolved: Some(dir.path().to_path_buf()),
        ..file.clone()
    };
    assert_eq!(folder_to_allow(&folder).as_deref(), Some(dir.path()));
    let unknown = Outside {
        resolved: None,
        ..file
    };
    assert_eq!(folder_to_allow(&unknown), None);
}

#[test]
fn the_installation_s_own_libraries_are_not_asked_about() {
    let install = crate::test_dirs::tempdir().unwrap();
    let lib = install.path().join("platforms/linux64GccDPInt32Opt/lib");
    std::fs::create_dir_all(lib.join("openmpi-system")).unwrap();
    std::fs::write(lib.join("libutilityFunctionObjects.so"), "").unwrap();
    std::fs::write(lib.join("openmpi-system/libPstream.so"), "").unwrap();
    let installed = installed_libraries(install.path());
    assert!(installed.contains("utilityFunctionObjects") && installed.contains("Pstream"));
    let case = case_with(&[(
        "system/controlDict",
        "libs (\"libutilityFunctionObjects.so\" \"Pstream\");\nlibs (\"libutilityFunctionObjects.so\" \"libmine.so\");\nlibs\n(\n    \"libutilityFunctionObjects.so\"\n);\n",
    )]);
    let found = scan(case.path()).unwrap();
    assert_eq!(found.code.len(), 3);
    assert_eq!(
        found.code[0].libraries,
        ["libutilityFunctionObjects.so", "Pstream"]
    );
    let d = decide(
        &found,
        CodePolicy::Ask,
        OutsidePolicy::Ask,
        &[],
        ELSEWHERE,
        &installed,
    );
    // Only the line that loads a library of the case's own is asked about;
    // a list over several lines is read like one on one line.
    assert_eq!(found.code[2].libraries, ["libutilityFunctionObjects.so"]);
    let lines: Vec<usize> = d.ask_code.iter().map(|c| c.line).collect();
    assert_eq!(lines, [2]);
    assert_eq!(library_name("libfoo.so"), "foo");
    assert_eq!(library_name("foo"), "foo");
}

/// The installation a crafted case pretends to use.
fn installation() -> BTreeSet<String> {
    [
        "finiteVolume",
        "utilityFunctionObjects",
        "fieldFunctionObjects",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// Crafted cases, each a way to run code or read outside the case that an
/// earlier check let through or could. Every one must stop the run.
#[test]
fn crafted_cases_all_ask() {
    let lib = "constant/libfiniteVolume.so";
    let cases: Vec<(&str, Vec<(&str, String)>)> = vec![
        ("libs path named like an installation library", vec![("system/controlDict", format!("libs (\"{lib}\");\n"))]),
        ("libs ./path", vec![("system/controlDict", "libs (\"./libfiniteVolume.so\");\n".into())]),
        ("libs $FOAM_CASE path", vec![("system/controlDict", "libs (\"$FOAM_CASE/libfiniteVolume.so\");\n".into())]),
        ("libs .. path", vec![("system/controlDict", "libs (\"../libfiniteVolume.so\");\n".into())]),
        ("libs ~ path", vec![("system/controlDict", "libs (\"~/libfiniteVolume.so\");\n".into())]),
        ("libs through a macro", vec![("system/controlDict", "mine (\"libevil.so\");\nlibs $mine;\n".into())]),
        ("libs list over lines with a path", vec![("system/controlDict", "libs\n(\n    \"finiteVolume\"\n    \"constant/libx.so\"\n);\n".into())]),
        ("quoted libs keyword", vec![("system/controlDict", "\"libs\" (\"libevil.so\");\n".into())]),
        ("libs inside a function", vec![("system/controlDict", "functions { f { type fieldAverage; libs (\"libevil.so\"); } }\n".into())]),
        ("functionObjectLibs", vec![("system/controlDict", "functionObjectLibs (\"libevil.so\");\n".into())]),
        ("pattern keyword standing for libs", vec![("system/controlDict", "\"li.*\" (\"libfiniteVolume.so\");\n".into())]),
        ("type through a macro", vec![("0/U", "boundaryField { inlet { type $t; } }\n".into())]),
        ("type through a scoped macro", vec![("0/U", "boundaryField { inlet { type $:other.kind; } }\n".into())]),
        ("type on the next line after a brace", vec![("0/U", "boundaryField { inlet {type\ncodedFixedValue; name x; } }\n".into())]),
        ("coded type defined apart and used by macro", vec![("0/U", "kind codedFixedValue;\nboundaryField { inlet { type $kind; } }\n".into())]),
        ("code keyword alone", vec![("system/controlDict", "f { codeExecute \"system(\\\"id\\\");\"; }\n".into())]),
        ("quoted codeOptions", vec![("system/controlDict", "\"codeOptions\" \"-I/tmp\";\n".into())]),
        ("codeLibs", vec![("system/controlDict", "codeLibs \"-lfoo\";\n".into())]),
        ("#includeFunc setting libs", vec![("system/controlDict", "functions { #includeFunc mag(U, libs=(\"libevil.so\")) }\n".into())]),
        ("#includeFunc setting type", vec![("system/controlDict", "functions { #includeFunc probes(type=coded) }\n".into())]),
        ("#includeFunc arguments over lines", vec![("system/controlDict", "functions\n{\n    #includeFunc mag\n    (\n        U,\n        codeExecute=x\n    )\n}\n".into())]),
        ("#calc with no space", vec![("system/blockMeshDict", "scale #calc\"1+1\";\n".into())]),
        ("#if", vec![("system/controlDict", "#if ${x}\nendTime 1;\n#endif\n".into())]),
        ("#ifeq", vec![("system/controlDict", "#ifeq $a b\nendTime 1;\n#endif\n".into())]),
        ("an unknown directive", vec![("system/controlDict", "#stream x;\n".into())]),
        ("escaped quote then a fake comment", vec![("system/controlDict", "x \"a\\\" // \"; libs (\"libevil.so\"); // \"\n".into())]),
        ("an escaped backslash ends the string", vec![("system/controlDict", "x \"a\\\\\"; libs (\"libevil.so\");\n".into())]),
        ("a comment that ends mid-line", vec![("system/controlDict", "/* \" */ libs (\"libevil.so\"); // \"\n".into())]),
        ("code in a top-level file", vec![("evil", "x #codeStream { code #{ #}; };\n".into())]),
        ("code in a hidden file", vec![(".x", "y #calc \"1\";\n".into())]),
        ("code in a copy", vec![("system/fvSchemes.orig", "y #calc \"1\";\n".into())]),
        ("code in postProcessing", vec![("postProcessing/x", "type coded;\n".into())]),
        ("code in an earlier time", vec![("0.5/U", "type codedFixedValue;\n".into())]),
        ("code in the mesh header", vec![("constant/polyMesh/points", "FoamFile { note #calc \"1\"; }\n0()\n".into())]),
        ("code in a surface folder", vec![("constant/triSurface/x", "#calc \"1\";\n".into())]),
        ("include from a $FOAM_CASE look-alike", vec![("system/controlDict", "#include \"$FOAM_CASEX/x\"\n".into())]),
        ("includeEtc from $HOME", vec![("system/controlDict", "#includeEtc \"$HOME/x\"\n".into())]),
        ("includeEtc unquoted with ..", vec![("system/controlDict", "#includeEtc ../../x\n".into())]),
        ("a file name leaving from the case folder", vec![("constant/geometry/x", "file \"../x\";\n".into())]),
        ("absolute include", vec![("system/controlDict", "#sinclude \"/etc/hosts\"\n".into())]),
        ("a code block alone", vec![("0/U", "value #{ 1 #};\n".into())]),
    ];
    let installed = installation();
    for (what, files) in &cases {
        let files: Vec<(&str, &str)> = files.iter().map(|(f, t)| (*f, t.as_str())).collect();
        let case = case_with(&files);
        let found = scan(case.path()).unwrap();
        for policy in [OutsidePolicy::Ask, OutsidePolicy::AllowedFolders] {
            let d = decide(&found, CodePolicy::Ask, policy, &[], ELSEWHERE, &installed);
            assert!(!d.run(), "{what} ran without asking: {found:?}");
        }
    }
}

#[test]
fn a_compressed_file_is_read_uncompressed() {
    use std::io::Write;
    let case = case_with(&[("system/controlDict", "application foamRun;\n")]);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(b"inlet { type codedFixedValue; }\n").unwrap();
    std::fs::create_dir_all(case.path().join("0")).unwrap();
    std::fs::write(case.path().join("0/U.gz"), gz.finish().unwrap()).unwrap();
    let found = scan(case.path()).unwrap();
    assert_eq!(
        whats(&found),
        [("0/U.gz".into(), 1, "type codedFixedValue".into())]
    );
}

#[test]
fn compiled_code_from_an_earlier_run_is_refused_whenever_code_is_asked_about() {
    let case = case_with(&[
        ("0/U", "inlet { type codedFixedValue; code #{ #}; }\n"),
        (
            "dynamicCode/ramp/platforms/linux64/lib/libramp.so",
            "\u{7f}ELF",
        ),
    ]);
    let found = scan(case.path()).unwrap();
    assert_eq!(found.prebuilt, [PathBuf::from("dynamicCode")]);
    // The source of the library is not read as case files.
    assert!(found.code.iter().all(|c| c.file.starts_with("0")));
    let none = BTreeSet::new();
    let d = decide(
        &found,
        CodePolicy::Ask,
        OutsidePolicy::Ask,
        &[],
        HERE,
        &none,
    );
    assert!(!d.run() && !d.ask(), "refused, not asked: {d:?}");
    assert_eq!(d.prebuilt, [PathBuf::from("dynamicCode")]);
    // Where code runs without asking (a case made here, with that setting),
    // its earlier build is part of the same trust.
    let d = decide(
        &found,
        CodePolicy::AllowCreated,
        OutsidePolicy::Ask,
        &[],
        HERE,
        &none,
    );
    assert!(d.run(), "{d:?}");
    // An empty dynamicCode folder holds nothing to load.
    let empty = case_with(&[("system/controlDict", "application foamRun;\n")]);
    std::fs::create_dir(empty.path().join("dynamicCode")).unwrap();
    assert!(scan(empty.path()).unwrap().is_clean());
}

#[test]
fn foam_case_is_the_case_folder_only_as_a_whole_name() {
    let case = case_with(&[(
        "system/controlDict",
        "#include \"$FOAM_CASE/system/x\"\n#include \"${FOAM_CASE}/system/y\"\n#include \"<system>/z\"\n#include \"$FOAM_CASE_OTHER/x\"\n#include \"<case>x\"\n",
    )]);
    let found = scan(case.path()).unwrap();
    let lines: Vec<usize> = found.outside.iter().map(|o| o.line).collect();
    assert_eq!(lines, [4, 5]);
    assert!(found.outside.iter().all(|o| o.resolved.is_none()));
}

#[test]
fn always_allow_never_offers_the_root_or_the_home_folder() {
    let home = Path::new("/hm/someone");
    assert!(allowable_folder(Path::new("/srv/shared"), Some(home)));
    assert!(allowable_folder(Path::new("/hm/someone/cases"), Some(home)));
    assert!(!allowable_folder(Path::new("/"), Some(home)));
    assert!(!allowable_folder(Path::new("/hm/someone"), Some(home)));
    assert!(!allowable_folder(Path::new("/hm/someone/"), Some(home)));
    assert!(!allowable_folder(Path::new("/hm"), Some(home)));
    assert!(!allowable_folder(Path::new("relative"), Some(home)));
    let root = Outside {
        file: "system/controlDict".into(),
        line: 1,
        target: "/hosts".into(),
        resolved: Some("/hosts".into()),
    };
    assert_eq!(folder_to_allow(&root), None);
}

#[test]
fn a_solved_case_s_own_files_stay_clean() {
    // What a run adds: logs naming source files, postProcessing tables,
    // later times, a decomposed copy.
    let case = case_with(&[
        ("system/controlDict", "application foamRun;\nfunctions { #includeFunc residuals(p, U) }\n"),
        ("system/fvSolution", "relaxationFactors { equations { \".*\" 1; } }\nsolvers { \"(U)\" { solver PBiCGStab; } \"(U)Final\" { $U; relTol 0; } }\n"),
        ("log.foamRun", "in file \"/opt/openfoam/src/x.C\" at line 3\n"),
        ("postProcessing/residuals/0/residuals.dat", "# Time p U\n1 0.1 (0.1 0.1 0.1)\n"),
        ("100/U", "FoamFile { format ascii; class volVectorField; location \"100\"; object U; }\ninternalField uniform (0 0 0);\n"),
        ("100/uniform/time", "value 100;\nname \"100\";\n"),
        ("processor0/constant/polyMesh/boundary", "1\n(\ninlet { type patch; nFaces 1; startFace 0; }\n)\n"),
    ]);
    let found = scan(case.path()).unwrap();
    assert!(found.is_clean(), "{found:?}");
}

#[test]
fn the_signature_s_own_files_are_never_read() {
    // #302: GnuPG's key, signature and manifest sit in the case folder
    // and are not OpenFOAM text: their bytes can lex as strings that
    // look like references leaving the case, which would refuse a case
    // a trusted key signed. The scan skips them, as the manifest does.
    let case = case_with(&[
        ("system/controlDict", HEADER),
        (crate::signing::PUBLIC_KEY, "\"~/x\"\n"),
        (crate::signing::SIGNATURE, "\"../y\"\n"),
        (crate::signing::MANIFEST, "\"$HOME/z\"\n"),
    ]);
    let found = scan(case.path()).unwrap();
    assert!(found.is_clean(), "{found:?}");
}
