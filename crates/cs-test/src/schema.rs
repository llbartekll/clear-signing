use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TestFile {
    pub descriptor: PathBuf,
    #[serde(
        default,
        rename = "dataProvider",
        skip_serializing_if = "Option::is_none"
    )]
    pub data_provider: Option<DataProviderStub>,
    pub tests: Vec<TestCase>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TestCase {
    Calldata(CalldataCase),
    Eip712(Eip712Case),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalldataCase {
    pub description: String,
    /// Stable case identifier of the ERC-7730 spec test suite. Not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Spec section and sentence that require the behaviour. Not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<serde_json::Value>,
    /// Decoded form of `rawTx`, for readers of the file. Not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call: Option<serde_json::Value>,
    #[serde(rename = "rawTx")]
    pub raw_tx: String,
    #[serde(default, rename = "txHash", skip_serializing_if = "Option::is_none")]
    pub tx_hash: Option<String>,
    /// Transaction sender, backing `@.from` fields. Supplied explicitly (as a
    /// wallet would) since it is not recoverable from an unsigned `rawTx`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub expected: Expected,
    #[serde(
        default,
        rename = "dataProvider",
        skip_serializing_if = "Option::is_none"
    )]
    pub data_provider: Option<DataProviderStub>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Eip712Case {
    pub description: String,
    /// Stable case identifier of the ERC-7730 spec test suite. Not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Spec section and sentence that require the behaviour. Not used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<serde_json::Value>,
    pub data: serde_json::Value,
    pub expected: Expected,
    #[serde(
        default,
        rename = "dataProvider",
        skip_serializing_if = "Option::is_none"
    )]
    pub data_provider: Option<DataProviderStub>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Expected {
    pub intent: String,
    #[serde(
        default,
        rename = "interpolatedIntent",
        skip_serializing_if = "Option::is_none"
    )]
    pub interpolated_intent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldEntry>,
}

/// Ordered field entry — labels are not unique because array-iteration paths
/// (e.g. `signers.[]`) produce multiple entries with the same label. Entries
/// are compared positionally; the `IndexMap`-keyed-by-label form is gone.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldEntry {
    pub label: String,
    pub value: FieldValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum FieldValue {
    Value(String),
    Nested(NestedExpected),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedExpected {
    pub intent: String,
    #[serde(
        default,
        rename = "interpolatedIntent",
        skip_serializing_if = "Option::is_none"
    )]
    pub interpolated_intent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldEntry>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataProviderStub {
    #[serde(default)]
    pub tokens: HashMap<String, TokenStub>,
    #[serde(default, rename = "addressNames")]
    pub address_names: HashMap<String, String>,
    #[serde(default, rename = "ensNames")]
    pub ens_names: HashMap<String, String>,
    #[serde(default, rename = "nftCollectionNames")]
    pub nft_collection_names: HashMap<String, String>,
    #[serde(default, rename = "blockTimestamps")]
    pub block_timestamps: HashMap<String, u64>,
    /// Plaintexts a stub wallet can decrypt, keyed by the 0x-hex handle the
    /// descriptor's `encryption` annotation points at. A handle that is absent
    /// models a wallet that cannot decrypt (the fallback-label path).
    #[serde(default, rename = "decryptedValues")]
    pub decrypted_values: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenStub {
    pub symbol: String,
    pub decimals: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl DataProviderStub {
    pub fn merged(file_level: Option<&Self>, case_level: Option<&Self>) -> Self {
        let mut out = file_level.cloned().unwrap_or_default();
        if let Some(case) = case_level {
            for (k, v) in &case.tokens {
                out.tokens.insert(k.clone(), v.clone());
            }
            for (k, v) in &case.address_names {
                out.address_names.insert(k.clone(), v.clone());
            }
            for (k, v) in &case.ens_names {
                out.ens_names.insert(k.clone(), v.clone());
            }
            for (k, v) in &case.nft_collection_names {
                out.nft_collection_names.insert(k.clone(), v.clone());
            }
            for (k, v) in &case.block_timestamps {
                out.block_timestamps.insert(k.clone(), *v);
            }
            for (k, v) in &case.decrypted_values {
                out.decrypted_values.insert(k.clone(), v.clone());
            }
        }
        out
    }
}

impl TestCase {
    pub fn description(&self) -> &str {
        match self {
            TestCase::Calldata(c) => &c.description,
            TestCase::Eip712(c) => &c.description,
        }
    }

    pub fn expected(&self) -> &Expected {
        match self {
            TestCase::Calldata(c) => &c.expected,
            TestCase::Eip712(c) => &c.expected,
        }
    }

    pub fn case_provider(&self) -> Option<&DataProviderStub> {
        match self {
            TestCase::Calldata(c) => c.data_provider.as_ref(),
            TestCase::Eip712(c) => c.data_provider.as_ref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_spec_test_suite_keys() {
        let case: TestCase = serde_json::from_str(
            r#"{
                "id": "formats/raw/uint",
                "description": "d",
                "spec": { "section": "Field formats", "quote": "q" },
                "call": { "chainId": 1, "to": "0x00", "function": "f()", "args": [] },
                "rawTx": "0x",
                "expected": { "intent": "i", "fields": [] }
            }"#,
        )
        .expect("calldata case with suite keys");
        assert!(
            matches!(case, TestCase::Calldata(c) if c.id.as_deref() == Some("formats/raw/uint"))
        );

        let case: TestCase = serde_json::from_str(
            r#"{
                "id": "context/eip712/match",
                "description": "d",
                "spec": { "section": "Context section", "quote": "q" },
                "data": {},
                "expected": { "intent": "i", "fields": [] }
            }"#,
        )
        .expect("EIP-712 case with suite keys");
        assert!(matches!(case, TestCase::Eip712(_)));
    }

    #[test]
    fn still_rejects_unknown_keys() {
        let r: Result<TestCase, _> = serde_json::from_str(
            r#"{ "description": "d", "rawTx": "0x", "rawtx": "0x", "expected": { "intent": "i", "fields": [] } }"#,
        );
        assert!(r.is_err());
    }
}
