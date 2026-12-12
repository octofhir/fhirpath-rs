# FHIRPath Test Coverage Report

Generated on: 2026-12-12
Implementation: fhirpath-rs (octofhir-fhirpath)

## Executive Summary

Source `fhir-test-cases r5/fhirpath/tests-fhir-r5.xml @ bde5d07950c72143c025919be776c4b2938649f4`

Translation against the [HL7 R5 AddressUse ConceptMap](https://hl7.org/fhir/R5/cm-address-use-v2.json.html) uses its published local fixture. Other terminology calls use the configured HTTP provider.

### Overall Statistics

| Metric | Count | Percentage |
|--------|-------|------------|
| **Total Test Suites** | 118 | 100% |
| **Total Individual Tests** | 1925 | 100% |
| **Passing Tests** | 1758 | 91.3% |
| **Failing Tests** | 83 | 4.3% |
| **Error Tests** | 33 | 1.7% |
| **Skipped Tests** | 51 | 2.6% |

## Test Results by Suite

Of 1874 executed tests, 1758 passed (93.8%). The full-suite rate above includes skipped tests in the denominator. See the [isolated stress results](test-cases/official/STRESS.md) for the separately run `hacker` group.

### 🟡 OFFICIAL-R5 (91.3% - 1758/1925 tests)

- **Comparable.json** - 100.0% (3/3 tests) (Complete)
- **Precision.json** - 100.0% (6/6 tests) (Complete)
- **TerminologyTests.json** - 100.0% (3/3 tests) (Complete)
- **cdaTests.json** - 100.0% (3/3 tests) (Complete)
- **comments.json** - 100.0% (9/9 tests) (Complete)
- **defineVariable.json** - 100.0% (21/21 tests) (Complete)
- **documentFunctions.json** - 100.0% (142/142 tests) (Complete)
- **from-Zulip.json** - 100.0% (2/2 tests) (Complete)
- **index-part.json** - 100.0% (1/1 tests) (Complete)
- **isSemanticChecks.json** - 100.0% (38/38 tests) (Complete)
- **miscEngineTests.json** - 100.0% (4/4 tests) (Complete)
- **period.json** - 100.0% (2/2 tests) (Complete)
- **polymorphics.json** - 100.0% (4/4 tests) (Complete)
- **primitivesWithoutValue.json** - 100.0% (12/12 tests) (Complete)
- **testAbs.json** - 100.0% (4/4 tests) (Complete)
- **testAggregate.json** - 100.0% (4/4 tests) (Complete)
- **testAll.json** - 100.0% (4/4 tests) (Complete)
- **testBasics.json** - 100.0% (8/8 tests) (Complete)
- **testBooleanImplies.json** - 100.0% (9/9 tests) (Complete)
- **testBooleanLogicAnd.json** - 100.0% (9/9 tests) (Complete)
- **testBooleanLogicOr.json** - 100.0% (9/9 tests) (Complete)
- **testBooleanLogicXOr.json** - 100.0% (9/9 tests) (Complete)
- **testCase.json** - 100.0% (4/4 tests) (Complete)
- **testCeiling.json** - 100.0% (4/4 tests) (Complete)
- **testCollectionBoolean.json** - 100.0% (6/6 tests) (Complete)
- **testCombine--.json** - 100.0% (3/3 tests) (Complete)
- **testConformsTo.json** - 100.0% (3/3 tests) (Complete)
- **testContainsCollection.json** - 100.0% (9/9 tests) (Complete)
- **testContainsString.json** - 100.0% (12/12 tests) (Complete)
- **testCount.json** - 100.0% (4/4 tests) (Complete)
- **testDiv.json** - 100.0% (21/21 tests) (Complete)
- **testDivide.json** - 100.0% (10/10 tests) (Complete)
- **testDollar.json** - 100.0% (5/5 tests) (Complete)
- **testEncodeDecode.json** - 100.0% (8/8 tests) (Complete)
- **testEndsWith.json** - 100.0% (12/12 tests) (Complete)
- **testEquality.json** - 100.0% (46/46 tests) (Complete)
- **testEquivalent.json** - 100.0% (31/31 tests) (Complete)
- **testEscapeUnescape.json** - 100.0% (7/7 tests) (Complete)
- **testExclude.json** - 100.0% (4/4 tests) (Complete)
- **testExists.json** - 100.0% (5/5 tests) (Complete)
- **testExp.json** - 100.0% (3/3 tests) (Complete)
- **testExtension.json** - 100.0% (4/4 tests) (Complete)
- **testFirstLast.json** - 100.0% (2/2 tests) (Complete)
- **testFloor.json** - 100.0% (4/4 tests) (Complete)
- **testFunctionArgumentContext.json** - 100.0% (9/9 tests) (Complete)
- **testGreatorOrEqual.json** - 100.0% (32/32 tests) (Complete)
- **testHasValue.json** - 100.0% (3/3 tests) (Complete)
- **testIif.json** - 100.0% (12/12 tests) (Complete)
- **testIn.json** - 100.0% (8/8 tests) (Complete)
- **testIndexOf.json** - 100.0% (6/6 tests) (Complete)
- **testIndexer.json** - 100.0% (17/17 tests) (Complete)
- **testInheritance.json** - 100.0% (24/24 tests) (Complete)
- **testIntersect.json** - 100.0% (4/4 tests) (Complete)
- **testJoin.json** - 100.0% (2/2 tests) (Complete)
- **testLength.json** - 100.0% (6/6 tests) (Complete)
- **testLiterals.json** - 100.0% (83/83 tests) (Complete)
- **testLn.json** - 100.0% (3/3 tests) (Complete)
- **testLog.json** - 100.0% (5/5 tests) (Complete)
- **testMatches.json** - 100.0% (16/16 tests) (Complete)
- **testMiscellaneousAccessorTests.json** - 100.0% (3/3 tests) (Complete)
- **testMod.json** - 100.0% (26/26 tests) (Complete)
- **testMultiply.json** - 100.0% (6/6 tests) (Complete)
- **testNEquality.json** - 100.0% (27/27 tests) (Complete)
- **testNotEquivalent.json** - 100.0% (24/24 tests) (Complete)
- **testNow.json** - 100.0% (2/2 tests) (Complete)
- **testObservations.json** - 100.0% (10/10 tests) (Complete)
- **testPlus.json** - 100.0% (36/36 tests) (Complete)
- **testPolarityLeading.json** - 100.0% (6/6 tests) (Complete)
- **testPolarityOperand.json** - 100.0% (15/15 tests) (Complete)
- **testPower.json** - 100.0% (6/6 tests) (Complete)
- **testPrecedence.json** - 100.0% (6/6 tests) (Complete)
- **testQuantity.json** - 100.0% (11/11 tests) (Complete)
- **testQuantityUnitComparison.json** - 100.0% (8/8 tests) (Complete)
- **testRepeat.json** - 100.0% (6/6 tests) (Complete)
- **testReplace.json** - 100.0% (6/6 tests) (Complete)
- **testReplaceMatches.json** - 100.0% (7/7 tests) (Complete)
- **testRound.json** - 100.0% (3/3 tests) (Complete)
- **testSelect.json** - 100.0% (3/3 tests) (Complete)
- **testSingle.json** - 100.0% (2/2 tests) (Complete)
- **testSkip.json** - 100.0% (8/8 tests) (Complete)
- **testSort.json** - 100.0% (10/10 tests) (Complete)
- **testSplit.json** - 100.0% (8/8 tests) (Complete)
- **testSqrt.json** - 100.0% (3/3 tests) (Complete)
- **testStartsWith.json** - 100.0% (14/14 tests) (Complete)
- **testSubSetOf.json** - 100.0% (5/5 tests) (Complete)
- **testSubstring.json** - 100.0% (19/19 tests) (Complete)
- **testSuperSetOf.json** - 100.0% (4/4 tests) (Complete)
- **testTail.json** - 100.0% (2/2 tests) (Complete)
- **testTake.json** - 100.0% (9/9 tests) (Complete)
- **testToChars.json** - 100.0% (1/1 tests) (Complete)
- **testToDecimal.json** - 100.0% (5/5 tests) (Complete)
- **testToInteger.json** - 100.0% (5/5 tests) (Complete)
- **testToString.json** - 100.0% (5/5 tests) (Complete)
- **testToday.json** - 100.0% (2/2 tests) (Complete)
- **testTrace.json** - 100.0% (2/2 tests) (Complete)
- **testTrim.json** - 100.0% (6/6 tests) (Complete)
- **testTruncate.json** - 100.0% (4/4 tests) (Complete)
- **testType.json** - 100.0% (30/30 tests) (Complete)
- **testUnion.json** - 100.0% (13/13 tests) (Complete)
- **testVariables.json** - 100.0% (4/4 tests) (Complete)
- **testWhere.json** - 100.0% (5/5 tests) (Complete)
- **testTypes.json** - 99.3% (134/135 tests) (Partial)
- **LowBoundary.json** - 97.3% (36/37 tests) (Partial)
- **HighBoundary.json** - 97.0% (32/33 tests) (Partial)
- **testComplexEquality.json** - 95.9% (47/49 tests) (Partial)
- **testDistinct.json** - 94.4% (34/36 tests) (Partial)
- **testLessThan.json** - 94.4% (34/36 tests) (Partial)
- **testGreaterThan.json** - 93.9% (31/33 tests) (Partial)
- **testLessOrEqual.json** - 93.9% (31/33 tests) (Partial)
- **testMinus.json** - 91.7% (11/12 tests) (Partial)
- **testResultTypes.json** - 82.5% (80/97 tests) (Partial)
- **testConcatenate.json** - 80.0% (4/5 tests) (Partial)
- **testTypeNames.json** - 80.0% (68/85 tests) (Partial)
- **testQuantityArithmetic.json** - 75.0% (72/96 tests) (Partial)
- **HTMLChecks.json** - 71.4% (5/7 tests) (Partial)
- **testSystemQuantity.json** - 70.4% (19/27 tests) (Partial)
- **hacker.json** - 0.0% (0/51 tests) (51 skipped, 0 errors)
- **testLargeExponents.json** - 0.0% (0/33 tests) (⚠️ 33 errors)

## Results by Pass Rate

### ✅ Fully Passing (100%)

- **Comparable.json** - 3/3 tests (official-r5)
- **Precision.json** - 6/6 tests (official-r5)
- **TerminologyTests.json** - 3/3 tests (official-r5)
- **cdaTests.json** - 3/3 tests (official-r5)
- **comments.json** - 9/9 tests (official-r5)
- **defineVariable.json** - 21/21 tests (official-r5)
- **documentFunctions.json** - 142/142 tests (official-r5)
- **from-Zulip.json** - 2/2 tests (official-r5)
- **index-part.json** - 1/1 tests (official-r5)
- **isSemanticChecks.json** - 38/38 tests (official-r5)
- **miscEngineTests.json** - 4/4 tests (official-r5)
- **period.json** - 2/2 tests (official-r5)
- **polymorphics.json** - 4/4 tests (official-r5)
- **primitivesWithoutValue.json** - 12/12 tests (official-r5)
- **testAbs.json** - 4/4 tests (official-r5)
- **testAggregate.json** - 4/4 tests (official-r5)
- **testAll.json** - 4/4 tests (official-r5)
- **testBasics.json** - 8/8 tests (official-r5)
- **testBooleanImplies.json** - 9/9 tests (official-r5)
- **testBooleanLogicAnd.json** - 9/9 tests (official-r5)
- **testBooleanLogicOr.json** - 9/9 tests (official-r5)
- **testBooleanLogicXOr.json** - 9/9 tests (official-r5)
- **testCase.json** - 4/4 tests (official-r5)
- **testCeiling.json** - 4/4 tests (official-r5)
- **testCollectionBoolean.json** - 6/6 tests (official-r5)
- **testCombine--.json** - 3/3 tests (official-r5)
- **testConformsTo.json** - 3/3 tests (official-r5)
- **testContainsCollection.json** - 9/9 tests (official-r5)
- **testContainsString.json** - 12/12 tests (official-r5)
- **testCount.json** - 4/4 tests (official-r5)
- **testDiv.json** - 21/21 tests (official-r5)
- **testDivide.json** - 10/10 tests (official-r5)
- **testDollar.json** - 5/5 tests (official-r5)
- **testEncodeDecode.json** - 8/8 tests (official-r5)
- **testEndsWith.json** - 12/12 tests (official-r5)
- **testEquality.json** - 46/46 tests (official-r5)
- **testEquivalent.json** - 31/31 tests (official-r5)
- **testEscapeUnescape.json** - 7/7 tests (official-r5)
- **testExclude.json** - 4/4 tests (official-r5)
- **testExists.json** - 5/5 tests (official-r5)
- **testExp.json** - 3/3 tests (official-r5)
- **testExtension.json** - 4/4 tests (official-r5)
- **testFirstLast.json** - 2/2 tests (official-r5)
- **testFloor.json** - 4/4 tests (official-r5)
- **testFunctionArgumentContext.json** - 9/9 tests (official-r5)
- **testGreatorOrEqual.json** - 32/32 tests (official-r5)
- **testHasValue.json** - 3/3 tests (official-r5)
- **testIif.json** - 12/12 tests (official-r5)
- **testIn.json** - 8/8 tests (official-r5)
- **testIndexOf.json** - 6/6 tests (official-r5)
- **testIndexer.json** - 17/17 tests (official-r5)
- **testInheritance.json** - 24/24 tests (official-r5)
- **testIntersect.json** - 4/4 tests (official-r5)
- **testJoin.json** - 2/2 tests (official-r5)
- **testLength.json** - 6/6 tests (official-r5)
- **testLiterals.json** - 83/83 tests (official-r5)
- **testLn.json** - 3/3 tests (official-r5)
- **testLog.json** - 5/5 tests (official-r5)
- **testMatches.json** - 16/16 tests (official-r5)
- **testMiscellaneousAccessorTests.json** - 3/3 tests (official-r5)
- **testMod.json** - 26/26 tests (official-r5)
- **testMultiply.json** - 6/6 tests (official-r5)
- **testNEquality.json** - 27/27 tests (official-r5)
- **testNotEquivalent.json** - 24/24 tests (official-r5)
- **testNow.json** - 2/2 tests (official-r5)
- **testObservations.json** - 10/10 tests (official-r5)
- **testPlus.json** - 36/36 tests (official-r5)
- **testPolarityLeading.json** - 6/6 tests (official-r5)
- **testPolarityOperand.json** - 15/15 tests (official-r5)
- **testPower.json** - 6/6 tests (official-r5)
- **testPrecedence.json** - 6/6 tests (official-r5)
- **testQuantity.json** - 11/11 tests (official-r5)
- **testQuantityUnitComparison.json** - 8/8 tests (official-r5)
- **testRepeat.json** - 6/6 tests (official-r5)
- **testReplace.json** - 6/6 tests (official-r5)
- **testReplaceMatches.json** - 7/7 tests (official-r5)
- **testRound.json** - 3/3 tests (official-r5)
- **testSelect.json** - 3/3 tests (official-r5)
- **testSingle.json** - 2/2 tests (official-r5)
- **testSkip.json** - 8/8 tests (official-r5)
- **testSort.json** - 10/10 tests (official-r5)
- **testSplit.json** - 8/8 tests (official-r5)
- **testSqrt.json** - 3/3 tests (official-r5)
- **testStartsWith.json** - 14/14 tests (official-r5)
- **testSubSetOf.json** - 5/5 tests (official-r5)
- **testSubstring.json** - 19/19 tests (official-r5)
- **testSuperSetOf.json** - 4/4 tests (official-r5)
- **testTail.json** - 2/2 tests (official-r5)
- **testTake.json** - 9/9 tests (official-r5)
- **testToChars.json** - 1/1 tests (official-r5)
- **testToDecimal.json** - 5/5 tests (official-r5)
- **testToInteger.json** - 5/5 tests (official-r5)
- **testToString.json** - 5/5 tests (official-r5)
- **testToday.json** - 2/2 tests (official-r5)
- **testTrace.json** - 2/2 tests (official-r5)
- **testTrim.json** - 6/6 tests (official-r5)
- **testTruncate.json** - 4/4 tests (official-r5)
- **testType.json** - 30/30 tests (official-r5)
- **testUnion.json** - 13/13 tests (official-r5)
- **testVariables.json** - 4/4 tests (official-r5)
- **testWhere.json** - 5/5 tests (official-r5)

### 🟡 Well Implemented (70%+)

- **testTypes.json** - 99.3% (134/135 tests) (official-r5)
- **LowBoundary.json** - 97.3% (36/37 tests) (official-r5)
- **HighBoundary.json** - 97.0% (32/33 tests) (official-r5)
- **testComplexEquality.json** - 95.9% (47/49 tests) (official-r5)
- **testDistinct.json** - 94.4% (34/36 tests) (official-r5)
- **testLessThan.json** - 94.4% (34/36 tests) (official-r5)
- **testGreaterThan.json** - 93.9% (31/33 tests) (official-r5)
- **testLessOrEqual.json** - 93.9% (31/33 tests) (official-r5)
- **testMinus.json** - 91.7% (11/12 tests) (official-r5)
- **testResultTypes.json** - 82.5% (80/97 tests) (official-r5)
- **testConcatenate.json** - 80.0% (4/5 tests) (official-r5)
- **testTypeNames.json** - 80.0% (68/85 tests) (official-r5)
- **testQuantityArithmetic.json** - 75.0% (72/96 tests) (official-r5)
- **HTMLChecks.json** - 71.4% (5/7 tests) (official-r5)
- **testSystemQuantity.json** - 70.4% (19/27 tests) (official-r5)

### 🟠 Partially Implemented (30-70%)

None currently.

### 🔴 Major Issues (0-30%)

- **hacker.json** - 0.0% (0/51 tests) - Skipped (official-r5)
- **testLargeExponents.json** - 0.0% (0/33 tests) - Missing (official-r5)

## Remaining differences

Actual failures stay counted above; classifications do not turn them into passes.

| Case | Cause | Explanation | Reference |
|---|---|---|---|
| HTMLChecks/htmlTest06 | unclassified | Needs investigation | — |
| HTMLChecks/htmlTest07 | unclassified | Needs investigation | — |
| HighBoundary/HighBoundaryDateMonth | test | The input is Date and FHIRPath 3.x boundaries preserve the input type. The snapshot expects dateTime for a year-month Date. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#lowboundaryprecision-integer-decimal-quantity-date-datetime-time) |
| LowBoundary/LowBoundaryDateMonth | test | The input is Date and FHIRPath 3.x boundaries preserve the input type. The snapshot expects dateTime for a year-month Date. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#lowboundaryprecision-integer-decimal-quantity-date-datetime-time) |
| testComplexEquality/testComplexEquality26 | unclassified | Needs investigation | — |
| testComplexEquality/testComplexEquality45 | unclassified | Needs investigation | — |
| testConcatenate/testConcatenate4 | unclassified | Needs investigation | — |
| testDistinct/testDistinct29 | test | FHIRPath 3.x says false and empty equality both mean distinct items. These tests expect empty for dates of different precisions. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#distinct--collection) |
| testDistinct/testDistinct36 | test | FHIRPath 3.x says false and empty equality both mean distinct items. These tests expect empty for dates of different precisions. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#distinct--collection) |
| testGreaterThan/testGreaterThan29 | test | FHIRPath 3.x defines calendar-to-calendar conversion factors. The snapshot expects empty for these comparisons between calendar units. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#comparison) |
| testGreaterThan/testGreaterThan30 | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyEqualOtherUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyEqualSameUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyEquivalentOtherUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyEquivalentSameUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyLessOtherUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyGreaterSameUnit | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyToString | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyTimes | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyDivide | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyLowBoundary | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyEqualOtherUnitElement | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentQtyToStringElement | unclassified | Needs investigation | — |
| testLargeExponents/testSmallExponentQtyEquivalentSameUnit | unclassified | Needs investigation | — |
| testLargeExponents/testSmallExponentQtyToString | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecPlus | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecMinus | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecTimes | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecDivide | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecDiv | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecMod | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecRound | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecLowBoundary | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecHighBoundary | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecEqual | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecEquivalent | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDecGreater | unclassified | Needs investigation | — |
| testLargeExponents/testSmallExponentDecEquivalent | unclassified | Needs investigation | — |
| testLargeExponents/testSmallExponentDecPlus | unclassified | Needs investigation | — |
| testLargeExponents/testLargeExponentDateAdd | unclassified | Needs investigation | — |
| testLargeExponents/testHugeRoundPrecision | unclassified | Needs investigation | — |
| testLargeExponents/testNegativeRoundPrecision | unclassified | Needs investigation | — |
| testLargeExponents/testHugeQtyLowBoundaryPrecision | unclassified | Needs investigation | — |
| testLargeExponents/testNegativeQtyHighBoundaryPrecision | unclassified | Needs investigation | — |
| testLessOrEqual/testLessOrEqual28 | test | FHIRPath 3.x defines calendar-to-calendar conversion factors. The snapshot expects empty for these comparisons between calendar units. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#comparison) |
| testLessOrEqual/testLessOrEqual30 | unclassified | Needs investigation | — |
| testLessThan/testLessThan29 | test | FHIRPath 3.x defines calendar-to-calendar conversion factors. The snapshot expects empty for these comparisons between calendar units. | [source](https://build.fhir.org/ig/HL7/FHIRPath/#comparison) |
| testLessThan/testLessThan33 | unclassified | Needs investigation | — |
| testMinus/testMinus4 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic9 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic30 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic34 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic35 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic36 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic37 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic38 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic39 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic42 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic43 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic44 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic45 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic48 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic50 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic54 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic55 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic56 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic63 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic67 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic68 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic69 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic81 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic82 | unclassified | Needs investigation | — |
| testQuantityArithmetic/testQuantityArithmetic83 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes60 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes66 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes82 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes83 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes84 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes85 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes86 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes87 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes88 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes89 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes90 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes91 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes92 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes93 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes94 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes95 | unclassified | Needs investigation | — |
| testResultTypes/testResultTypes96 | unclassified | Needs investigation | — |
| testSystemQuantity/testSystemQuantity12 | unclassified | Needs investigation | — |
| testSystemQuantity/testSystemQuantity16 | unclassified | Needs investigation | — |
| testSystemQuantity/testSystemQuantity17 | unclassified | Needs investigation | — |
| testSystemQuantity/testSystemQuantity19 | unclassified | Needs investigation | — |
| testSystemQuantity/testSystemQuantity20 | unclassified | Needs investigation | — |
| testSystemQuantity/testQuantityUnitOnly1 | unclassified | Needs investigation | — |
| testSystemQuantity/testQuantityUnitOnly2 | unclassified | Needs investigation | — |
| testSystemQuantity/testQuantityUnitOnly3 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames11 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames12 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames15 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames16 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames19 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames20 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames31 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames37 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames38 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames39 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames40 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames50 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames63 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames65 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames68 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames74 | unclassified | Needs investigation | — |
| testTypeNames/testTypeNames84 | unclassified | Needs investigation | — |
| testTypes/testStringDateTimeToDate | unclassified | Needs investigation | — |

## Summary

The engine passed **91.3% of the cases in this report**, including any skipped cases in the denominator.

### Key Statistics
- **Test Suites**: 118
- **Total Tests**: 1925
- **Pass Rate**: 91.3%

---

*Report generated on: 2026-12-12 20:48:22*
*Command: `just test-official-r5` or `cargo run --package fhirpath-dev-tools --bin test-coverage -- --official r5`*
