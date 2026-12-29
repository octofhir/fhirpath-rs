<p align="center"><img src=".github/banner.png" alt="octo/fhirpath — FHIRPath for Rust, held to the spec text" width="100%"></p>

<p align="center"><b>A spec-first FHIRPath engine for Rust: correct, predictable evaluation over JSON FHIR resources.</b></p>

<p align="center">
  <a href="https://github.com/octofhir/fhirpath-rs/actions/workflows/ci.yml"><img src="https://github.com/octofhir/fhirpath-rs/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="https://crates.io/crates/octofhir-fhirpath"><img src="https://img.shields.io/crates/v/octofhir-fhirpath.svg" alt="crates.io"></a>
  <a href="https://docs.rs/octofhir-fhirpath"><img src="https://docs.rs/octofhir-fhirpath/badge.svg" alt="docs.rs"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0"></a>
</p>

## Try FHIRPath without Rust

On macOS or Linux, install the [OctoFHIR CLI](https://github.com/octofhir/fhir-toolbox/tree/main/cli)
with Homebrew. Pipe a synthetic R4 Patient into a local query.

```sh
brew install octofhir/tap/octofhir
echo '{"resourceType":"Patient","name":[{"given":["Ada","Louise"]}]}' |
  octofhir --offline path 'name.given.first()' -
```

The final `-` reads standard input. The result is `-: ["Ada"]`.
Follow the [Patient walkthrough](https://github.com/octofhir/.github/tree/main/examples/patient-r4)
to validate a profile, use WebAssembly or [connect an MCP client](https://github.com/octofhir/.github/tree/main/examples/patient-r4#connect-an-mcp-client).
For Rust applications, [embed the FHIRPath library](#library) directly.

## Supported Versions

| | Version |
| - | - |
| **FHIRPath** | [3.0.0 (STU3, Release 3)](https://hl7.org/fhirpath/STU3/), normative and STU parts, plus selected [3.1 ballot updates](spec/ballot-2026-11.md) from the [20 November snapshot](spec/), checked against the official fhir-test-cases R5 and R6 FHIRPath suites |
| **FHIR models** | R4, R4B and R5 via [octofhir-fhirschema](https://crates.io/crates/octofhir-fhirschema) |
| **FHIR extensions** | FHIR-specific functions (`resolve()`, `extension()`, `memberOf()`, `conformsTo()`, ...), `%terminologies`, `%factory` and `%server` per the FHIR API Incubator |
| **Document extensions** | HL7 Java `section()`, `entry()`, `entryIn()`, `resources()`, `resourcesIn()`, `sameSubject()`, `hasCoding()`; [contract](docs/src/content/docs/document-functions.mdx) (not standard FHIRPath) |
| **SQL on FHIR** | `getResourceKey()` / `getReferenceKey()` behind the `sql-on-fhir` feature |
| **Rust** | 1.98 or newer (MSRV, `rust-version` in `Cargo.toml`), edition 2024 |

The [R6 test report](TEST_COVERAGE_OFFICIAL_R6.md) measures the official suite.
The standalone [FHIRPath CLI server](crates/fhirpath-cli/src/cli/server/registry.rs)
currently uses the R5 model for R6 requests. See [conformance and benchmark reports](https://github.com/octofhir/.github/tree/main/reports)
for test inputs, limitations and reproduction steps.

## 🔌 Pluggable Architecture

**This library is highly pluggable.** In production, you can use our ModelProvider and other ecosystem components, or create your own custom implementations. The architecture supports:

- Custom ModelProvider implementations for FHIR structure definitions
- Pluggable terminology providers (tx.fhir.org, local, custom)
- User-defined function registries and extensions
- Custom evaluation contexts and variables

The standalone [FHIRPath CLI](crates/fhirpath-cli/README.md) supports expression evaluation, a REPL and server mode.

**Docs**: [API Documentation](https://docs.rs/octofhir-fhirpath) | **Spec coverage**: [TEST_COVERAGE.md](TEST_COVERAGE.md) | **Benchmarks**: [benchmark.md](benchmark.md) | **CLI**: [crates/fhirpath-cli/README.md](crates/fhirpath-cli/README.md) | **License**: MIT OR Apache-2.0

See [how to read primitive extensions](docs/src/content/docs/primitive-extensions.mdx) for repeating fields such as `Patient.name.given`.
For exact source decimals, use [`Collection::from_json_str`](docs/src/content/docs/json-precision.mdx).
Known official snapshot differences and cast compatibility are [documented separately](docs/src/content/docs/conformance-differences.mdx).

## Core Principles

- **Spec-first**: FHIRPath 3.0.0 (with 3.1 CI additions) implemented against the spec text and the official tests
- **Deterministic**: pure, predictable evaluation with no hidden state
- **Safe & Fast**: no unsafe code, thread-safe, async-ready
- **Pluggable**: decoupled engine, model provider, and terminology
- **Clear diagnostics**: transparent errors and detailed metadata
- **Zero warnings**: passes all clippy lints and maintains clean code standards

## Installation

### Library

The quick start uses these dependencies in `Cargo.toml`.

```toml
[dependencies]
octofhir-fhirpath = "0.5.16"
serde_json = "1"
tokio = { version = "1", features = ["macros", "rt"] }
```

The engine works with an async executor of your choice. These examples use
Tokio. The library only pulls in Tokio for the LSP transports. A custom
provider may still require its own runtime.

For a smaller dependency graph, set `default-features = false` on
`octofhir-fhirpath`. This drops the `tabled` renderer. The public
`BatchFormatter::format_table_report` method still returns a header, all
diagnostics and a summary. Its rows use tab-separated fields with backslashes,
tabs and line breaks escaped in messages. Enable the default
`diagnostic-tables` feature to retain bordered tables.

Both configurations support JSON diagnostics, invariant evaluation and HL7
document navigation, including canonical ValueSet URL checks.

### CLI

```bash
cargo install --git https://github.com/octofhir/fhirpath-rs fhirpath-cli
```

## Quick Start

Save this example as `src/main.rs` and run `cargo run`. It selects the two given names
from the official name. `EmptyModelProvider` lets you query JSON without loading
FHIR definitions.

```rust
use std::sync::Arc;

use octofhir_fhirpath::{
    Collection, EmptyModelProvider, EvaluationContext, FhirPathEngine, FhirPathValue,
    create_function_registry,
};
use serde_json::json;

#[tokio::main(flavor = "current_thread")]
async fn main() -> octofhir_fhirpath::Result<()> {
    let model = Arc::new(EmptyModelProvider);
    let engine = FhirPathEngine::new(Arc::new(create_function_registry()), model.clone()).await?;

    let patient = FhirPathValue::resource(json!({
        "resourceType": "Patient",
        "name": [{ "use": "official", "family": "Smith", "given": ["Alice", "A."] }],
        "active": true
    }));
    let context = EvaluationContext::new(Collection::single(patient), model, None, None, None);

    // "name.given" is evaluated against the root resource, like "Patient.name.given"
    let result = engine
        .evaluate("name.where(use = 'official').given", &context)
        .await?;
    let names = result.value.to_json_value();
    assert_eq!(names, json!(["Alice", "A."]));
    println!("{names}");
    Ok(())
}
```

When expressions need FHIR type information, pass a schema-backed provider instead, such as `octofhir_fhirschema::EmbeddedSchemaProvider::r4()` from
[octofhir-fhirschema](https://crates.io/crates/octofhir-fhirschema). The remaining
`EvaluationContext::new` arguments are the optional terminology, validation and trace
providers.

### Evaluate a typed field

A JSON string alone cannot tell the engine whether a field is a date or plain text.
Pass the declared FHIR type when evaluating a field outside its parent resource.
Here the same context supports a type check and a date comparison.

```rust
use std::sync::Arc;

use octofhir_fhirpath::{EmptyModelProvider, FhirPathEngine, create_function_registry};
use serde_json::json;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = FhirPathEngine::new(
        Arc::new(create_function_registry()),
        Arc::new(EmptyModelProvider),
    )
    .await?;
    let birth_date = Arc::new(json!("2000-01-02"));
    let context = engine
        .prepare_context(birth_date, Some("date"), &Default::default())
        .await?;

    for expression in ["$this is date", "$this < @2001-01-01"] {
        let result = engine.evaluate(expression, &context).await?;
        assert_eq!(result.value.to_json_value(), json!(true));
    }
    Ok(())
}
```

### Repeated queries on a stable model

Use `engine.prepare_context(Arc::new(patient_json), None, &Default::default()).await`
when several expressions share a JSON resource and a stable model. The engine
reuses element types across prepared contexts, including lookups that returned
no declared type. Failed lookups are retried. After replacing the provider’s
schemas, call `engine.clear_element_type_cache()` and prepare fresh contexts.

For a provider whose answers change between calls, use `EvaluationContext::new`
as in the example above. Ordinary property navigation then queries the provider
directly. See [cache invalidation](docs/EVALUATOR_PERFORMANCE.md#schema-cache-invalidation-follow-up-2026-09-10).

### Expression limits

The parser enforces `ParserConfig::max_depth` in fast and analysis modes.
The default limit of 100 applies to delimiter nesting and syntax tree depth,
including unparenthesized operator chains. See
[FP0001](docs/src/content/docs/errors/FP0001.mdx) for custom parser settings.

For workloads that evaluate user-supplied expressions, set optional limits on
the context before evaluation.

```rust
context.set_max_collection_items(Some(10_000));
context.set_max_string_bytes(Some(1024 * 1024));
```

These checks apply to the input, intermediate results and final values.
[FP0064](docs/src/content/docs/errors/FP0064.mdx) stops evaluation if a collection
has too many items. [FP0065](docs/src/content/docs/errors/FP0065.mdx) stops it
if a string exceeds the UTF-8 byte limit. Both default to unlimited. Keep
independent memory and time limits, especially for large resources.

## CLI Usage

```bash
octofhir-fhirpath evaluate "Patient.name.given" --input patient.json
octofhir-fhirpath repl --input patient.json
octofhir-fhirpath server --port 8080
```

See [crates/fhirpath-cli/README.md](crates/fhirpath-cli/README.md) for full options and output formats.

## Architecture

- **Parser**: Configurable AST generation with validation
- **Evaluator**: `FhirPathEngine` with AST cache and auto-context detection
- **Values**: Rich type system with UCUM quantities, temporal types, JSON-backed resources
- **Context**: Built-in variables (`%context`, `%resource`, `%terminologies`, `%sct`, `%loinc`, etc.)
- **Pluggable**: ModelProvider trait for FHIR structure definitions, opt-in terminology

## Key Features

- **Zero-copy evaluation**: `Arc<JsonValue>` for efficient resource sharing
- **Deterministic**: No implicit IO, all external services are explicit
- **Smart context**: Auto-detects FHIR root context (`name.given` → `Patient.name.given`)
- **Performance**: AST cache for repeated expressions
- **JSON-first**: Direct integration with real-world FHIR payloads
- **Precision**: UCUM quantities and precise temporal operations
- **Metadata-aware**: Optional type/path/index preservation for tooling

## Code Quality

- **No unsafe code**: the library crate is compiled with `#![deny(unsafe_code)]`
- **Clippy clean**: lints are part of the quality gate
- **Tested**: unit and integration tests in `crates/octofhir-fhirpath/tests`, plus the
  spec suites described below

Run `just qa` (format, clippy, tests) to verify all quality checks pass.

## Spec Compliance

The engine tracks FHIRPath 3.x (STU3, with the 3.1 CI build in [`spec/`](spec/)).

- **Curated gate**: `just test-coverage` runs 1291 tests (the R5 suite plus FHIRPath 3
  features) and every one must pass. See [TEST_COVERAGE.md](TEST_COVERAGE.md).
- **Official suites** use the [13 December 2026 HL7 snapshot](https://github.com/FHIR/fhir-test-cases/commit/7872e11b347d9662703c3c2944ea2d53d9b387e4).
  Run `just test-official-r5` and `just test-official-r6` for the report-only suites.
  Both versions include 142 document-extension tests. Each also includes 51 stress
  cases run [separately](test-cases/official/STRESS.md) via `just test-official-stress`.

| Official suite | Total | Executed | Passed | Passed among executed |
|---|---:|---:|---:|---:|
| [R5](TEST_COVERAGE_OFFICIAL_R5.md) | 1,936 | 1,885 | 1,828 | 97.0% |
| [R6](TEST_COVERAGE_OFFICIAL_R6.md) | 1,932 | 1,881 | 1,824 | 97.0% |

All 11 cases added per version since 10 December pass. The
[snapshot comparison](test-cases/official/README.md#snapshot-comparison)
links to reports from both runs.

The pass rate across all cases is 94.4% for each version when the 51 separately
run stress tests are included in the denominator. Each standard run has 24
mismatches and 33 errors. See the [test methodology](test-cases/official/) for
input verification and terminology fixtures.

The [November ballot notes](spec/ballot-2026-11.md) cover ordered lists,
quantity arithmetic, and optional order-sensitive equivalence.
Use `context.enable_ordered_equivalence()` before evaluating in Rust, or run

```sh
octofhir-fhirpath evaluate 'list(1,2) ~ list(2,1)' --ordered-equivalence --input '{"resourceType":"Patient"}'
```

This returns `false`. Without the flag the same expression returns `true`.
The option affects only `~` and `!~`, including comparisons of repeated fields.

```fhirpath
list(name.given, name.family) // Given names followed by family names
list(2, {}, 1, 2)             // 2, 1, 2
8 'm' / 4 'cm'                // 200 '1'
```

FHIRPath 3.x features include instance selectors (`Coding { system: 'x', code: 'y' }`,
`{ : }`), `sort()` with `asc`/`desc`, `pathname()`, the Long type with `toLong()`,
the date/time component functions, `duration()`/`difference()`, `toDate()`/`toDateTime()`
with format codes, regex flags, and quantities per the 3.1 unit rules: UCUM arithmetic
(`3 'm' + 3 'cm'` is `303 'cm'`, `12 'cm' * 3 'cm'` is `36 'cm2'`), `toQuantity(unit)`,
calendar/UCUM time units in equality and equivalence (`1 year = 12 months`), and
`%rootResource`.

For FHIR quantities, `unit` is display text. UCUM conversion uses `code` with
`system = 'http://unitsofmeasure.org'`. For example, a weight labeled `lbs` with
code `[lb_av]` keeps its original label on navigation. Arithmetic uses the code.
Two quantities with only a display unit can compare when their labels match.
The `%factory` API follows the FHIR API Incubator, and the SQL on FHIR functions
`getResourceKey()` / `getReferenceKey()` are available behind the `sql-on-fhir` feature.

Compile-time `is`-guard checks (§1.11.1) are available through
`parse_with_type_guard_analysis`.

Known gaps: the precision of decimals written with an exponent in JSON input (`9.5e2`) for
`lowBoundary`/`highBoundary`. Where the official tests and the specification text disagree,
the engine follows the specification: `distinct()` of incomparable dates,
calendar-duration comparisons (`1 year > 2 months` is `true`, since 1 year = 12 months),
and the result type of `@2014.highBoundary(6)` (a Date). `as()` on a multi-item collection
is applied per item, because FHIR's own invariants rely on it.

## Resources & Support

- 📚 **[API Docs](https://docs.rs/octofhir-fhirpath)** - Complete API reference
- 🐛 **[Issues](https://github.com/octofhir/fhirpath-rs/issues)** - Bug reports and features
- 💬 **[Discussions](https://github.com/octofhir/fhirpath-rs/discussions)** - Community support
- 🌟 **[FHIRPath Spec](http://hl7.org/fhirpath/)** - Official specification
- 💝 **[Sponsor](https://boosty.to/octoshikari)** - Support development

## License

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

---

**Built by the OctoFHIR team**
### Minimal evaluation and editor transports

Evaluation retains platform UCUM arithmetic without enabling its regex/fuzzy unit
search helpers. The normal library uses only the futures helpers needed by the VM.

```toml
octofhir-fhirpath = "0.5.5"
# For a stdio editor server, use this declaration instead:
# octofhir-fhirpath = { version = "0.5.5", default-features = false, features = ["lsp-stdio"] }
```

Choose one dependency declaration. The existing `lsp` feature continues to include
both stdio and WebSocket transports and its previous upstream helper features.
