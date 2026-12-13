# Isolated HL7 stress results

Run `just test-official-stress` from the workspace root. Each case starts a
fresh debug worker with a 128 MiB Rust heap cap and a 2 s wall timeout
including startup. The heap limit excludes stacks and native allocations.
Timed out or aborted workers never count as passes. A mismatch indicates
the ordinary test runner disagreed with the recorded expectation, even
where HL7 also allows a different resource limit. These results are
separate from the standard conformance run.

The [13 December snapshot](README.md#snapshot-comparison) kept all 51 stress
cases and their inputs unchanged in each version. The results below remain
from the 10 December snapshot. The 13 December update ran only the standard
suites.

After [the overflow fix](https://github.com/octofhir/fhirpath-rs/commit/756d40b500c7017b4bd189abbbeece888491ecfa),
the date addition, time addition and decimal square cases were rerun in both
versions. A second targeted run covered the integer and decimal power cases
and the round case. A third run covered deep parentheses, nested functions,
chained methods and chained binary operators. The default parser now enforces
its documented depth limit and rejects all four as required by their syntax
expectations. All reruns used the original heap cap and wall timeout with no
optional item or string limits. The remaining rows retain their results from
the [full run](https://github.com/octofhir/fhirpath-rs/commit/b4fb720de35afcea6e3a1c8f418ce3995bde4220).

## R5 (51 cases)

Source `fhir-test-cases r5/fhirpath/tests-fhir-r5.xml @ bde5d07950c72143c025919be776c4b2938649f4`

- heap limit — 21
- mismatch — 2
- passed — 26
- timeout — 2

## R6 (51 cases)

Source `fhir-test-cases r6/fhirpath/tests-fhir-r6.xml @ bde5d07950c72143c025919be776c4b2938649f4`

- heap limit — 20
- mismatch — 2
- passed — 26
- timeout — 3

## Individual results

| Case | R5 | R6 |
|---|---|---|
| `testHackerReDoSMatches` | passed | passed |
| `testHackerReDoSMatchesFull` | passed | passed |
| `testHackerReDoSReplaceMatches` | passed | passed |
| `testHackerReDoSNested` | passed | passed |
| `testHackerReDoSData` | passed | passed |
| `testHackerStringReplace` | heap limit | heap limit |
| `testHackerStringReplaceMatches` | timeout | timeout |
| `testHackerStringReplaceEmpty` | heap limit | heap limit |
| `testHackerStringConcat` | heap limit | heap limit |
| `testHackerStringAmpersand` | heap limit | heap limit |
| `testHackerStringEncode` | heap limit | timeout |
| `testHackerStringEscape` | timeout | timeout |
| `testHackerStringJoin` | heap limit | heap limit |
| `testHackerStringAggregate` | heap limit | heap limit |
| `testHackerCollectionSelect` | heap limit | heap limit |
| `testHackerCollectionCombine` | heap limit | heap limit |
| `testHackerCollectionDescendants` | heap limit | heap limit |
| `testHackerCollectionSplit` | heap limit | heap limit |
| `testHackerCollectionRepeat` | passed | passed |
| `testHackerQuadraticDistinct` | heap limit | heap limit |
| `testHackerQuadraticIsDistinct` | heap limit | heap limit |
| `testHackerQuadraticSubsetOf` | heap limit | heap limit |
| `testHackerQuadraticEquivalent` | heap limit | heap limit |
| `testHackerQuadraticIntersect` | heap limit | heap limit |
| `testHackerQuadraticExclude` | heap limit | heap limit |
| `testHackerQuadraticUnion` | heap limit | heap limit |
| `testHackerQuadraticSort` | heap limit | heap limit |
| `testHackerRepeatForever` | passed | passed |
| `testHackerTraceHuge` | heap limit | heap limit |
| `testHackerRepeatNested` | heap limit | heap limit |
| `testHackerDeepParentheses` | passed | passed |
| `testHackerDeepFunctions` | passed | passed |
| `testHackerDeepNot` | passed | passed |
| `testHackerDeepOperators` | passed | passed |
| `testHackerNumberPower` | passed | passed |
| `testHackerNumberDecimalPower` | passed | passed |
| `testHackerNumberBigDecimal` | passed | passed |
| `testHackerNumberBigQuantity` | passed | passed |
| `testHackerNumberRound` | passed | passed |
| `testHackerNumberBoundary` | passed | passed |
| `testHackerNumberDateAdd` | passed | passed |
| `testHackerNumberDateAddSeconds` | passed | passed |
| `testHackerNumberTimeAdd` | passed | passed |
| `testHackerNumberDateBoundary` | mismatch | mismatch |
| `testHackerNumberLongString` | passed | passed |
| `testHackerNumberIntegerAdd` | passed | passed |
| `testHackerNumberIntegerSubtract` | passed | passed |
| `testHackerNumberIntegerMultiply` | passed | passed |
| `testHackerNumberIntegerSquare` | passed | passed |
| `testHackerNumberDecimalSquare` | passed | passed |
| `testHackerNumberQuantitySquare` | mismatch | mismatch |
