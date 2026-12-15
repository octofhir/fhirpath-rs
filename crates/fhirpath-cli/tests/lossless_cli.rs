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
