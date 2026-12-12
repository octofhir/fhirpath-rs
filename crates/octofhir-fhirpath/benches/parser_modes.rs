//! Parser throughput measurements, kept separate from correctness and coverage tests.

use divan::{Bencher, black_box, counter::ItemsCount};
use octofhir_fhirpath::parser::{ParsingMode, parse_with_mode};

const EXPRESSIONS: &[&str] = &[
    "Patient.name.given.first()",
    "age > 18 and status = 'active'",
    "value * 2.5 + offset",
    "items.where(active = true).count() > 0",
    "Patient.name.first()",
    "true and false or true",
    "a = b",
    "Patient.extension.value.as(string)",
];

fn main() {
    divan::main();
}

#[divan::bench(args = EXPRESSIONS)]
fn fast(bencher: Bencher, expression: &str) {
    assert!(parse_with_mode(expression, ParsingMode::Fast).success);
    bencher
        .counter(ItemsCount::new(1_usize))
        .bench_local(|| black_box(parse_with_mode(black_box(expression), ParsingMode::Fast)));
}

#[divan::bench(args = EXPRESSIONS)]
fn analysis(bencher: Bencher, expression: &str) {
    assert!(parse_with_mode(expression, ParsingMode::Analysis).success);
    bencher.counter(ItemsCount::new(1_usize)).bench_local(|| {
        black_box(parse_with_mode(
            black_box(expression),
            ParsingMode::Analysis,
        ))
    });
}

fn lossless_input(bencher: Bencher, json: &str) {
    use divan::counter::BytesCount;
    use octofhir_fhirpath::core::node::FhirNode;
    FhirNode::parse_json(json).unwrap();
    bencher
        .counter(BytesCount::new(json.len()))
        .bench_local(|| black_box(FhirNode::parse_json(black_box(json)).unwrap()));
}

#[divan::bench(args = [1, 64, 512])]
fn observation_components(bencher: Bencher, count: usize) {
    let component = r#"{"code":{"text":"pressure"},"valueQuantity":{"value":120.00,"system":"http://unitsofmeasure.org","code":"mm[Hg]"}}"#;
    let components = vec![component; count].join(",");
    lossless_input(
        bencher,
        &format!(r#"{{"resourceType":"Observation","status":"final","component":[{components}]}}"#),
    );
}

#[divan::bench(args = [1, 12, 48])]
fn nested_questionnaire(bencher: Bencher, depth: usize) {
    let mut item =
        r#"{"linkId":"leaf","type":"decimal","initial":[{"valueDecimal":1.50e-3}]}"#.to_owned();
    for i in 0..depth {
        item = format!(r#"{{"linkId":"group-{i}","type":"group","item":[{item}]}}"#);
    }
    lossless_input(
        bencher,
        &format!(r#"{{"resourceType":"Questionnaire","item":[{item}]}}"#),
    );
}
