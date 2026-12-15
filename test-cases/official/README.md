# Official FHIRPath test suites

Unmodified copies of the HL7 test suites from
[fhir-test-cases](https://github.com/FHIR/fhir-test-cases), converted to the JSON
suite format the dev-tools runners read. The `source` field of every suite records the
upstream file and commit. The current snapshot is [7872e11b, 13 December 2026](https://github.com/FHIR/fhir-test-cases/commit/7872e11b347d9662703c3c2944ea2d53d9b387e4).

```
official/
  r5/  tests-fhir-r5.xml  testSchema.xsd  <group>.json ...  input/*.json
  r6/  tests-fhir-r6.xml  testSchema.xsd  <group>.json ...  input/*.json
```

- One JSON suite per XML `<group>`. Every attribute and element the test schema
  defines is carried over (`mode`, `context`, `contextType`, `ordered`, `testing`,
  `version`, ...), and `outputs` keeps each output's text as written.
- `input/` holds the resources the tests reference: upstream JSON as is, FHIR XML
  converted by `convert-fhir-xml` against that version's schemas. `ccda.json` is upstream
  `r5/ccda.xml` read by `fml xml read` (fml-rs) over the CDA logical model
  (hl7.cda.uv.core 2.0.3-sd), with `resourceType` added; the same file is in `test-cases/input`.

## Snapshot comparison

The [13 December 2026 snapshot](https://github.com/FHIR/fhir-test-cases/commit/7872e11b347d9662703c3c2944ea2d53d9b387e4)
adds eleven cases per FHIR version to the [10 December snapshot](https://github.com/FHIR/fhir-test-cases/commit/bde5d07950c72143c025919be776c4b2938649f4).
Eight check time and dateTime precision in `lowBoundary()` and `highBoundary()`.
Three check the `linkId` of nested `Questionnaire.item` elements reached through
a content reference. All 22 additions passed.

The same engine ran both snapshots. All 3,846 earlier cases retained their
expressions, expectations and other test data. The same 24 mismatches and 33
input errors remain in each version. Each standard run excludes 51 stress
cases from its executed count.

| Snapshot | Suite report | Total | Executed | Passed | Mismatches | Errors | Stress |
|---|---|---:|---:|---:|---:|---:|---:|
| 10 December | [R5](https://github.com/octofhir/fhirpath-rs/blob/8d2c913482210ada16fc622eba4d136d841b62c3/TEST_COVERAGE_OFFICIAL_R5.md) | 1,925 | 1,874 | 1,817 | 24 | 33 | 51 |
| 13 December | [R5](../../TEST_COVERAGE_OFFICIAL_R5.md) | 1,936 | 1,885 | 1,828 | 24 | 33 | 51 |
| 10 December | [R6](https://github.com/octofhir/fhirpath-rs/blob/8d2c913482210ada16fc622eba4d136d841b62c3/TEST_COVERAGE_OFFICIAL_R6.md) | 1,921 | 1,870 | 1,813 | 24 | 33 | 51 |
| 13 December | [R6](../../TEST_COVERAGE_OFFICIAL_R6.md) | 1,932 | 1,881 | 1,824 | 24 | 33 | 51 |

## R4 validator invariants

These regression tests exercise expressions from the HL7 validator corpus.
They are separate from the R5 and R6 FHIRPath suite counts above.

```sh
cargo test --locked -p octofhir-fhirpath --test bundle_fragments --test resource_scope
```

- [Enrollment Bundle](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-enrl.json)
  uses UUID URNs for the MessageHeader sender and focus. Two local probes
  against this fixture check `entry.first().resource.sender.resolve().ofType(Organization).exists()`
  and `entry.first().resource.focus.resolve().ofType(List).exists()`.
  The tests cover exact URN and HTTPS matches, resources without a logical
  ID and ambiguous full URLs. Only unique absolute addresses resolve locally.
- In the [versioned document](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-document-versioned-references-good.json),
  `entry.first().resource.section.entry.resolve().meta.versionId` yields
  `1` and `2`. A local probe checks each target separately. On the
  [invalid document](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-document-versioned-references-bad.json),
  the requested third version is missing and the unversioned reference
  has two matches. Both return empty. This covers exact history references
  and unique Type/id aliases within a Bundle.
- A separate synthetic Bundle uses the same patient ID under two REST bases.
  For a Reference object in a top-level entry with a REST-style HTTP(S)
  `fullUrl`, `subject.resolve()` uses the containing entry's base, including
  for history references. A missing target stays empty even when a different
  base has the same ID and version. Detached strings lack owner identity,
  so `'Patient/1'.resolve()` still requires a unique alias.
- [Bundle fragment resolution](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-resolve-deep-profile.json)
  checks that every Observation can resolve its Device. A `#local` reference
  must resolve inside its own entry, including when two entries use the same ID.
- In [bundle-with-contained.json](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-with-contained.json),
  the contained affiliation's `organization` and service's `providedBy` both
  refer to `#`. Resolving either Reference object returns the owning
  Organization. The affiliation's `#usagent` points to a sibling. A detached
  `'#'` string has no owner, and duplicate IDs within one container leave
  the named reference unresolved. A standalone regression in
  `resource_scope.rs` also checks this pattern when the validator starts
  at a Reference or an OrganizationAffiliation. Named fragments use
  `%rootResource` to locate sibling resources in the Organization's
  `contained` array.
- [Bundle entry](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/bundle-invariant-profile.json)
  and [contained resource](https://github.com/FHIR/fhir-test-cases/blob/7872e11b347d9662703c3c2944ea2d53d9b387e4/validator/contained-invariant-profile.json)
  constraints distinguish `%context`, `%resource` and `%rootResource`. On
  `Patient.contained`, the owner is the Patient. On the contained
  Practitioner's name, the owner is the Practitioner. Prepared evaluation
  infers the owner from the original tree unless the host supplies one.

## Running

```
just test-official-r5    # report: TEST_COVERAGE_OFFICIAL_R5.md
just test-official-r6    # report: TEST_COVERAGE_OFFICIAL_R6.md
just test-official-stress
```

These runs are report-only. `just test-coverage` (the CI gate) does not include them.
Both versions run all 142 cases for the nine document extensions.
Official runs enable strict casts. Every remaining mismatch or error
counts as a failure. The original cases and expectations are never patched.
`failure-causes.json` records previously investigated result mismatches.
A new execution error in one of these cases remains unexplained. The runner
identifies an input outside the Decimal range from the parser error itself.
Adding `--require-classifications` rejects every unexplained difference.

The coverage and individual-case runners share immutable input trees. Each
fixture is parsed once per suite directory, preserving the original digits.
A rejected fixture stays in the cache and each affected test reports its own
load error. In this snapshot all 33 large-exponent cases reference the same
resource containing `1e999999999` and `1e-999999999`. These cases fail at
input loading, before the expressions run.

The parser applies Decimal limits to the shifted value and scale. For example,
`0.00000000000000000000000000000120e30` fits as `1.20` with precision 2.
The original token survives JSON serialization. The `lossless_json` tests
cover this case, negative precision and overflow without expanding exponents.
The two nonzero magnitudes in the HL7 fixture still exceed Decimal limits.

The runners use the complete [published R5 AddressUse ConceptMap](https://hl7.org/fhir/R5/cm-address-use-v2.json.html)
from [the dev-tools fixtures](../../crates/fhirpath-dev-tools/fixtures/cm-address-use-v2.json)
for that canonical URL in both versions. Its single source group lets primitive
codes be translated locally. Both runners also expand the unversioned
AdministrativeGender canonical locally for unfiltered requests. The
[ValueSet](../../crates/fhirpath-dev-tools/fixtures/ValueSet-administrative-gender.json)
includes the entire [CodeSystem](../../crates/fhirpath-dev-tools/fixtures/CodeSystem-administrative-gender.json).
Both files come from `hl7.fhir.r5.core#5.0.0`. The runners derive expansion
and code membership from these definitions. Requests with expansion parameters,
display validation, and unrelated operations still use the HTTP provider.
The production evaluator delegates all translations to the host provider.

HL7 wraps the 51 stress cases per version in `<hacker>`. Standard reports include
them in the suite total and show them as skipped. Run `just test-official-stress`
for the [separate stress results](STRESS.md). Each case has its own debug process,
a 128 MiB Rust heap budget and a 2 second wall timeout including startup.
Timeouts, allocator aborts and other process failures remain visible.
The limit excludes stacks and native allocations. Results vary by host and load.

To diagnose selected cases with optional limits on collection items or
UTF-8 bytes per string, build the same worker and specify the case names.
Targeted runs print outcomes without replacing the full report. Hitting a
configured limit is reported as `item limit` or `string limit`, even if the
case expected an execution error.

```bash
cargo build --locked -p fhirpath-dev-tools --features stress-worker --bin test-coverage
python3 -I test-cases/official/stress.py target/debug/test-coverage \
  --max-items 4096 --max-string-bytes 4096 \
  --case testHackerCollectionSelect --case testHackerStringReplaceMatches
```

To compare the full stress group against the same host limits, use the
diagnostic mode. It leaves the standard report unchanged.

```bash
python3 -I test-cases/official/stress.py target/debug/test-coverage \
  --diagnostic-all --max-items 4096 --max-string-bytes 4096
```

With these settings the local debug run completed all 102 workers within
the time and heap caps. Each version produced 24 passes, 15 item-limit
errors, 10 string-limit errors and two mismatches. The limits also stop two
cases that otherwise pass, `testHackerCollectionRepeat` and
`testHackerNumberLongString`. Choose settings that fit the application.
No diagnostic limit error counts as a pass.

The document group also has a deterministic offline integration test:

```bash
cargo test -p fhirpath-dev-tools --test document_functions
```

## Updating

```
git -C ../fhir-test-cases rev-parse HEAD
FTC_COMMIT=$(git -C ../fhir-test-cases rev-parse HEAD) just sync-official-tests ../fhir-test-cases
```

`sync.sh` regenerates everything here and then runs `verify.py`. `verify.py` is an
independent check: it reads each `<test>` in the XML and compares it with the JSON
(attributes, expression, outputs), and it confirms that every referenced input file
exists.
