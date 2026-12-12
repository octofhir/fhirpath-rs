# Isolated HL7 stress results

Run `just test-official-stress` from the workspace root. Each case starts a
fresh debug worker with a 128 MiB Rust heap cap and a 2 s wall timeout
including startup. The heap limit excludes stacks and native allocations.
Timed out or aborted workers never count as passes. A mismatch indicates
the ordinary test runner disagreed with the recorded expectation, even
where HL7 also allows a different resource limit. These results are
separate from the standard conformance run.

## R5 (51 cases)

Source `fhir-test-cases r5/fhirpath/tests-fhir-r5.xml @ bde5d07950c72143c025919be776c4b2938649f4`

- abnormal exit 101 — 3
- error — 3
- heap limit — 22
- mismatch — 2
- passed — 16
- timeout — 5

## R6 (51 cases)

Source `fhir-test-cases r6/fhirpath/tests-fhir-r6.xml @ bde5d07950c72143c025919be776c4b2938649f4`

- abnormal exit 101 — 3
- error — 3
- heap limit — 21
- mismatch — 4
- passed — 16
- timeout — 4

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
| `testHackerDeepParentheses` | timeout | mismatch |
| `testHackerDeepFunctions` | timeout | timeout |
| `testHackerDeepNot` | heap limit | heap limit |
| `testHackerDeepOperators` | timeout | mismatch |
| `testHackerNumberPower` | error | error |
| `testHackerNumberDecimalPower` | error | error |
| `testHackerNumberBigDecimal` | passed | passed |
| `testHackerNumberBigQuantity` | passed | passed |
| `testHackerNumberRound` | error | error |
| `testHackerNumberBoundary` | passed | passed |
| `testHackerNumberDateAdd` | passed | passed |
| `testHackerNumberDateAddSeconds` | abnormal exit 101 | abnormal exit 101 |
| `testHackerNumberTimeAdd` | abnormal exit 101 | abnormal exit 101 |
| `testHackerNumberDateBoundary` | mismatch | mismatch |
| `testHackerNumberLongString` | passed | passed |
| `testHackerNumberIntegerAdd` | passed | passed |
| `testHackerNumberIntegerSubtract` | passed | passed |
| `testHackerNumberIntegerMultiply` | passed | passed |
| `testHackerNumberIntegerSquare` | passed | passed |
| `testHackerNumberDecimalSquare` | abnormal exit 101 | abnormal exit 101 |
| `testHackerNumberQuantitySquare` | mismatch | mismatch |
