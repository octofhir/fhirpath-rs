//! Exercise input and output boundaries, including auto-detected NDJSON pipes.
use assert_cmd::Command;

#[test]
fn pipe_and_json_output_preserve_decimal_tokens() {
    let input = r#"{"resourceType":"Observation","valueDecimal":0.10000000000000000001}"#;
    let mut pipe = Command::new(assert_cmd::cargo::cargo_bin!("octofhir-fhirpath"));
    pipe.args(["--quiet", "evaluate", "value"])
        .write_stdin(format!("{input}\n"));
    pipe.assert().success().stdout("0.10000000000000000001\n");
    let mut json = Command::new(assert_cmd::cargo::cargo_bin!("octofhir-fhirpath"));
    json.args([
        "--quiet",
        "--output-format",
        "json",
        "evaluate",
        "value",
        "--input",
        input,
    ]);
    json.assert()
        .success()
        .stdout(predicates::str::contains("0.10000000000000000001"));
}

#[test]
fn ordered_equivalence_applies_to_single_and_streamed_inputs() {
    let patient = r#"{"resourceType":"Patient"}"#;
    for flag in [false, true] {
        let expected = !flag;
        for pipe in [false, true] {
            let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("octofhir-fhirpath"));
            cmd.args([
                "--quiet",
                "--output-format",
                "raw",
                "evaluate",
                "list(1,2) ~ list(2,1)",
            ]);
            if flag {
                cmd.arg("--ordered-equivalence");
            }
            if pipe {
                cmd.write_stdin(format!("{patient}\n{patient}\n"));
                cmd.assert()
                    .success()
                    .stdout(format!("{expected}\n").repeat(2));
            } else {
                cmd.args(["--input", patient]);
                cmd.assert().success().stdout(format!("[{expected}]\n"));
            }
        }
    }
}

#[test]
fn raw_evaluation_preserves_paths_through_metadata_collection() {
    let input = r#"{"resourceType":"Patient","name":[{"given":["Ada","Louise"]}],"birthDate":"2001-01-01"}"#;
    for (expression, expected) in [
        (
            "Patient.name.given.pathname()",
            serde_json::json!(["Patient.name[0].given[0]", "Patient.name[0].given[1]"]),
        ),
        (
            "Patient.birthDate.pathname(true)",
            serde_json::json!(["Patient.birthDate"]),
        ),
        ("Patient.name.given.count()", serde_json::json!([2])),
    ] {
        let mut cmd = Command::new(assert_cmd::cargo::cargo_bin!("octofhir-fhirpath"));
        let output = cmd
            .args([
                "--quiet",
                "--output-format",
                "raw",
                "evaluate",
                expression,
                "--input",
                input,
            ])
            .assert()
            .success();
        let actual: serde_json::Value =
            serde_json::from_slice(&output.get_output().stdout).unwrap();
        assert_eq!(actual, expected, "{expression}");
    }
}
