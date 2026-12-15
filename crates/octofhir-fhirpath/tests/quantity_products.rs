//! FHIR-58137 compares complete UCUM units before composing their atoms.
use octofhir_fhirpath::{
    FhirPathValue,
    testing::{test_context, test_engine},
};
use rust_decimal::Decimal;

#[tokio::test]
async fn products_and_ratios_use_the_finer_complete_unit() {
    let engine = test_engine().await;
    let context = test_context();
    for (expr, number, symbol) in [
        ("2 'm' * 7 'cm'", "1400", "cm2"),
        ("7 'cm' * 2 'm'", "1400", "cm2"),
        ("8 'm' / 4 'cm'", "200", "1"),
        ("3 '/m' / 2 '/cm'", "0.015", "1"),
        ("2 '/cm' / 4 '/m'", "50", "1"),
        ("2 'km/g' * 4 'm/mg'", "8", "km2/g2"),
        ("4 'm/mg' * 2 'km/g'", "8", "m2/mg2"),
        ("2 'km/g' / 4 'm/mg'", "0.5", "1"),
        ("4 'mg' / 2 'd'", "2", "mg/d"),
        ("8 'cm2' / 2 'cm'", "4", "cm"),
        ("3 'm' * 4 'cm2'", "12", "m.cm2"),
    ] {
        let result = engine.evaluate(expr, &context).await.unwrap();
        let Some(FhirPathValue::Quantity { value, unit, .. }) = result.value.first() else {
            panic!("{expr}: {:?}", result.value)
        };
        assert_eq!(*value, number.parse::<Decimal>().unwrap(), "{expr}");
        assert_eq!(unit.as_deref(), Some(symbol), "{expr}");
    }
}
