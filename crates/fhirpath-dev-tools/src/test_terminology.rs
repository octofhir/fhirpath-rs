//! Test-runner terminology. Resolve the published, single-source ConceptMap
//! locally so a bare primitive code can use its unambiguous source system.
//! All other terminology operations use the configured HTTP provider.

use async_trait::async_trait;
use octofhir_fhir_model::terminology::{
    ConnectionStatus, EquivalenceLevel, ExpandedValueSet, ExpansionParameters, LookupResult,
    SubsumptionResult, TerminologyProvider, TranslationResult, TranslationTarget, ValidationResult,
    ValueSetExpansion,
};
use octofhir_fhir_model::{HttpTerminologyProvider, Result};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct ConceptMap {
    url: String,
    group: [Group; 1],
}

#[derive(Debug, Deserialize)]
struct Group {
    source: String,
    target: String,
    element: Vec<Element>,
}

#[derive(Debug, Deserialize)]
struct Element {
    code: String,
    target: Vec<Target>,
}

#[derive(Debug, Deserialize)]
struct Target {
    code: String,
    relationship: Relationship,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Relationship {
    Equivalent,
    SourceIsBroaderThanTarget,
}

impl ConceptMap {
    fn translate(&self, code: &str, system: &str) -> TranslationResult {
        let [group] = &self.group;
        let targets: Vec<_> = group
            .element
            .iter()
            .filter(|e| e.code == code && (system.is_empty() || group.source == system))
            .flat_map(|e| &e.target)
            .map(|t| TranslationTarget {
                system: group.target.clone(),
                code: t.code.clone(),
                display: None,
                equivalence: match t.relationship {
                    Relationship::Equivalent => EquivalenceLevel::Equivalent,
                    Relationship::SourceIsBroaderThanTarget => EquivalenceLevel::Broader,
                },
            })
            .collect();
        TranslationResult {
            success: !targets.is_empty(),
            targets,
            message: None,
        }
    }
}

/// Fixture from https://hl7.org/fhir/R5/cm-address-use-v2.json, shared by both runners.
#[derive(Debug)]
pub struct TestTerminology {
    http: HttpTerminologyProvider,
    map: ConceptMap,
}

impl TestTerminology {
    /// Use the supplied HTTP endpoint for all requests outside the fixture.
    pub fn new(endpoint: String) -> Result<Self> {
        Ok(Self {
            http: HttpTerminologyProvider::new(endpoint)?,
            map: serde_json::from_str(include_str!("../fixtures/cm-address-use-v2.json"))
                .expect("invalid HL7 ConceptMap fixture"),
        })
    }
}

#[async_trait]
impl TerminologyProvider for TestTerminology {
    async fn translate_code(
        &self,
        code: &str,
        system: &str,
        map: Option<&str>,
    ) -> Result<TranslationResult> {
        if map == Some(self.map.url.as_str()) {
            return Ok(self.map.translate(code, system));
        }
        self.http.translate_code(code, system, map).await
    }

    async fn validate_code(&self, code: &str, system: &str, version: Option<&str>) -> Result<bool> {
        self.http.validate_code(code, system, version).await
    }

    async fn expand_valueset(
        &self,
        url: &str,
        parameters: Option<&ExpansionParameters>,
    ) -> Result<ValueSetExpansion> {
        self.http.expand_valueset(url, parameters).await
    }

    async fn lookup_code(
        &self,
        system: &str,
        code: &str,
        version: Option<&str>,
        properties: Option<Vec<&str>>,
    ) -> Result<LookupResult> {
        self.http
            .lookup_code(system, code, version, properties)
            .await
    }

    async fn validate_code_vs(
        &self,
        url: &str,
        system: Option<&str>,
        code: &str,
        display: Option<&str>,
    ) -> Result<ValidationResult> {
        self.http.validate_code_vs(url, system, code, display).await
    }

    async fn subsumes(&self, system: &str, parent: &str, child: &str) -> Result<SubsumptionResult> {
        self.http.subsumes(system, parent, child).await
    }

    async fn test_connection(&self) -> Result<ConnectionStatus> {
        self.http.test_connection().await
    }

    fn endpoint(&self) -> Option<&str> {
        self.http.endpoint()
    }

    async fn expand_valueset_resource(
        &self,
        url: &str,
        version: Option<&str>,
        count: Option<u32>,
    ) -> Result<ExpandedValueSet> {
        self.http
            .expand_valueset_resource(url, version, count)
            .await
    }

    async fn expand_valueset_definition(
        &self,
        value_set: &serde_json::Value,
        count: Option<u32>,
    ) -> Result<ExpandedValueSet> {
        self.http.expand_valueset_definition(value_set, count).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn fixture_requires_the_right_source_system_and_resolves_primitive_codes() {
        let provider = TestTerminology::new("https://example.invalid".into()).unwrap();
        let map = Some(provider.map.url.as_str());
        let result = provider.translate_code("work", "", map).await.unwrap();
        assert_eq!(result.targets[0].code, "O");
        let source = "http://hl7.org/fhir/address-use";
        let result = provider.translate_code("old", source, map).await.unwrap();
        assert_eq!(result.targets[0].code, "BA");
        assert!(matches!(
            result.targets[0].equivalence,
            EquivalenceLevel::Broader
        ));
        for (code, system) in [("work", "urn:other"), ("unknown", source)] {
            let result = provider.translate_code(code, system, map).await.unwrap();
            assert!(!result.success);
            assert!(result.targets.is_empty());
        }
    }
}
