use super::*;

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
            ("0/U".into(), 8, "A code block (#{ … #})".into()),
            ("constant/fvModels".into(), 1, "type coded".into()),
            ("system/blockMeshDict".into(), 1, "#calc".into()),
            ("system/blockMeshDict".into(), 2, "#codeStream".into()),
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
    // The link out is reported; the code behind it is not read.
    assert!(found.code.is_empty());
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
fn only_the_times_a_run_reads_are_scanned() {
    let code = "inlet { type codedFixedValue; }\n";
    let case = case_with(&[
        (
            "Allrun",
            "#!/bin/sh\n. $WM_PROJECT_DIR/bin/tools/RunFunctions\n",
        ),
        ("system/blockMeshDict.orig", "x #calc \"1+1\";\n"),
        ("0.orig/U", code),
        ("0/U", "inlet { type fixedValue; }\n"),
        ("0.5/U", code),  // an earlier result: not read by a run
        ("1/U", "ok;\n"), // the latest time: read (startFrom latestTime)
        ("postProcessing/x", code),
        ("dynamicCode/x", code),
        ("processor0/0/U", code),
        ("processor0/0.5/U", code),
        ("processor0/1/U", "ok;\n"),
        ("constant/triSurface/pipe.stl", code),
        ("log.foamRun", code),
    ]);
    let found = scan(case.path()).unwrap();
    assert_eq!(
        whats(&found),
        [("processor0/0/U".into(), 1, "type codedFixedValue".into())]
    );
    let case = case_with(&[("0/U", "ok;\n"), ("2/U", code), ("10/U", "ok;\n")]);
    assert!(scan(case.path()).unwrap().is_clean(), "10 is later than 2");
}

#[test]
fn a_file_too_large_is_listed_as_not_checked() {
    let case = case_with(&[("system/controlDict", "application foamRun;\n")]);
    let big = std::fs::File::create(case.path().join("system/huge")).unwrap();
    big.set_len(MAX_FILE_BYTES + 1).unwrap();
    let found = scan(case.path()).unwrap();
    assert_eq!(found.unchecked.len(), 1);
    assert_eq!(found.unchecked[0].0, PathBuf::from("system/huge"));
    assert!(found.unchecked[0].1.starts_with("larger than 64 MiB"));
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
    // Only the line that loads a library of the case's own, and the list
    // that can't be read on one line, are asked about.
    let lines: Vec<usize> = d.ask_code.iter().map(|c| c.line).collect();
    assert_eq!(lines, [2, 3]);
    assert_eq!(library_name("/x/libfoo.so"), "foo");
    assert_eq!(library_name("foo"), "foo");
}
