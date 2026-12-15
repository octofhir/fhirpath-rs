# FHIRPath Test Coverage Report

Generated on: 2026-12-13
Implementation: fhirpath-rs (octofhir-fhirpath)

## Executive Summary

This report covers the curated CI suite.

Translation against the [HL7 R5 AddressUse ConceptMap](https://hl7.org/fhir/R5/cm-address-use-v2.json.html) uses its published local fixture. Unfiltered AdministrativeGender expansion and code membership use the published R5 ValueSet and CodeSystem. Other terminology calls use the configured HTTP provider.

### Overall Statistics

| Metric | Count | Percentage |
|--------|-------|------------|
| **Total Test Suites** | 16 | 100% |
| **Total Individual Tests** | 1291 | 100% |
| **Passing Tests** | 1291 | 100.0% |
| **Failing Tests** | 0 | 0.0% |
| **Error Tests** | 0 | 0.0% |
| **Skipped Tests** | 0 | 0.0% |

## Test Results by Suite

### ✅ ANALYZER (100.0% - 28/28 tests)

- **analyzer.json** - 100.0% (28/28 tests) (Complete)

### ✅ BOOLEAN (100.0% - 47/47 tests)

- **boolean_logic.json** - 100.0% (3/3 tests) (Complete)
- **boolean_operations.json** - 100.0% (44/44 tests) (Complete)

### ✅ COLLECTION (100.0% - 122/122 tests)

- **collection_operations.json** - 100.0% (122/122 tests) (Complete)

### ✅ COMPARISON (100.0% - 218/218 tests)

- **comparison_operations.json** - 100.0% (218/218 tests) (Complete)

### ✅ CONVERSION (100.0% - 30/30 tests)

- **conversion_operations.json** - 100.0% (27/27 tests) (Complete)
- **type_operations.json** - 100.0% (3/3 tests) (Complete)

### ✅ DATES (100.0% - 85/85 tests)

- **date_time_operations.json** - 100.0% (85/85 tests) (Complete)

### ✅ FHIRPATH3 (100.0% - 115/115 tests)

- **fhirpath3_features.json** - 100.0% (115/115 tests) (Complete)

### ✅ MATH (100.0% - 147/147 tests)

- **math_operations.json** - 100.0% (147/147 tests) (Complete)

### ✅ OTHER (100.0% - 401/401 tests)

- **advanced_features.json** - 100.0% (2/2 tests) (Complete)
- **factory_functions.json** - 100.0% (16/16 tests) (Complete)
- **fhir_functions.json** - 100.0% (15/15 tests) (Complete)
- **integration_tests.json** - 100.0% (2/2 tests) (Complete)
- **other_operations.json** - 100.0% (366/366 tests) (Complete)

### ✅ STRING (100.0% - 98/98 tests)

- **string_operations.json** - 100.0% (98/98 tests) (Complete)

## Results by Pass Rate

### ✅ Fully Passing (100%)

- **analyzer.json** - 28/28 tests (analyzer)
- **boolean_logic.json** - 3/3 tests (boolean)
- **boolean_operations.json** - 44/44 tests (boolean)
- **collection_operations.json** - 122/122 tests (collection)
- **comparison_operations.json** - 218/218 tests (comparison)
- **conversion_operations.json** - 27/27 tests (conversion)
- **type_operations.json** - 3/3 tests (conversion)
- **date_time_operations.json** - 85/85 tests (dates)
- **fhirpath3_features.json** - 115/115 tests (fhirpath3)
- **math_operations.json** - 147/147 tests (math)
- **advanced_features.json** - 2/2 tests (other)
- **factory_functions.json** - 16/16 tests (other)
- **fhir_functions.json** - 15/15 tests (other)
- **integration_tests.json** - 2/2 tests (other)
- **other_operations.json** - 366/366 tests (other)
- **string_operations.json** - 98/98 tests (string)

### 🟡 Well Implemented (70%+)

None currently.

### 🟠 Partially Implemented (30-70%)

None currently.

### 🔴 Major Issues (0-30%)

None currently.

## Summary

The engine passed **100.0% of the cases in this report**, including any skipped cases in the denominator.

### Key Statistics
- **Test Suites**: 16
- **Total Tests**: 1291
- **Pass Rate**: 100.0%

---

*Report generated on: 2026-12-13 15:53:32*
*Command: `just test-coverage` or `cargo run --package fhirpath-dev-tools --bin test-coverage -- --min-tests 1291`*
