//! Shared render helpers used by both calldata and EIP-712 formatting.

use std::borrow::Cow;
use std::collections::HashMap;

use num_bigint::BigUint;

use crate::chain_names::CHAIN_NAMES;
use crate::decoder::ArgumentValue;
use crate::error::Error;
use crate::native_currencies::NATIVE_CURRENCIES;
use crate::outcome::{render_warning, FormatDiagnostic, RenderDiagnosticKind};
use crate::provider::DataProvider;
use crate::token::TokenMeta;
use crate::types::descriptor::Descriptor;
use crate::types::display::{
    DisplayField, FieldFormat, FormatParams, MapReference, UintLiteral, MAP_PATH_PREFIX,
};

/// Human-readable name for a chain ID.
///
/// The spec's `chainId` format converts the value "to a Blockchain name using
/// EIP-155 reference values", so the names are the `name` fields of the EIP-155
/// chain list at <https://chainid.network/chains.json> (e.g. 1 -> "Ethereum Mainnet").
/// An unknown chain ID renders as "Chain <id>".
pub(crate) fn chain_name(chain_id: u64) -> String {
    CHAIN_NAMES
        .binary_search_by_key(&chain_id, |&(id, _)| id)
        .map(|i| CHAIN_NAMES[i].1.to_string())
        .unwrap_or_else(|_| format!("Chain {chain_id}"))
}

/// [`chain_name`] for a chain ID of any width. A chain ID that does not fit in
/// `u64` is not in the EIP-155 list and renders as "Chain <decimal id>".
pub(crate) fn chain_name_from_biguint(chain_id: &BigUint) -> String {
    match u64::try_from(chain_id) {
        Ok(id) => chain_name(id),
        Err(_) => format!("Chain {chain_id}"),
    }
}

/// Diagnostic for a token whose `chainIdPath` chain ID does not fit in `u64`:
/// the token is unknown and its value renders raw.
pub(crate) fn unknown_token_chain_warning(kind: RenderDiagnosticKind) -> FormatDiagnostic {
    render_warning(
        kind,
        "token chain ID from chainIdPath does not fit in 64 bits; token is unknown",
    )
}

/// Diagnostic for a timestamp outside the range of a date: its value renders raw.
pub(crate) fn timestamp_out_of_range_warning() -> FormatDiagnostic {
    render_warning(
        RenderDiagnosticKind::TimestampOutOfRange,
        "timestamp is outside the range of a date",
    )
}

/// Resolve a `$.metadata.constants.xxx` reference to its string value, or return the input as-is.
pub(crate) fn resolve_metadata_constant_str(descriptor: &Descriptor, ref_str: &str) -> String {
    if let Some(const_name) = ref_str.strip_prefix("$.metadata.constants.") {
        descriptor
            .metadata
            .constants
            .get(const_name)
            .and_then(|v| v.as_str())
            .unwrap_or(ref_str)
            .to_string()
    } else {
        ref_str.to_string()
    }
}

fn parse_constant_to_biguint(val: &serde_json::Value) -> Option<BigUint> {
    match val {
        serde_json::Value::String(s) => {
            let hex_str = s
                .strip_prefix("0x")
                .or_else(|| s.strip_prefix("0X"))
                .unwrap_or(s);
            BigUint::parse_bytes(hex_str.as_bytes(), 16)
        }
        serde_json::Value::Number(n) => n.as_u64().map(BigUint::from),
        _ => None,
    }
}

/// Resolve a `$.metadata.constants.xxx` or literal hex reference to a BigUint.
pub(crate) fn resolve_metadata_constant_biguint(
    descriptor: &Descriptor,
    ref_path: &str,
) -> Option<BigUint> {
    if let Some(const_name) = ref_path.strip_prefix("$.metadata.constants.") {
        let val = descriptor.metadata.constants.get(const_name)?;
        parse_constant_to_biguint(val)
    } else {
        let hex_str = ref_path.strip_prefix("0x").unwrap_or(ref_path);
        BigUint::parse_bytes(hex_str.as_bytes(), 16)
    }
}

/// Get native token metadata for a chain from the EIP-155 chain list
/// (chainid.network). Unknown chains fall back to ETH with 18 decimals.
pub(crate) fn native_token_meta(chain_id: u64) -> TokenMeta {
    let (symbol, name, decimals) = NATIVE_CURRENCIES
        .binary_search_by_key(&chain_id, |&(id, ..)| id)
        .map(|i| {
            let (_, symbol, name, decimals) = NATIVE_CURRENCIES[i];
            (symbol, name, decimals)
        })
        .unwrap_or(("ETH", "Ether", 18));
    TokenMeta {
        symbol: symbol.to_string(),
        decimals,
        name: name.to_string(),
    }
}

/// Format a BigUint with decimal places.
pub(crate) fn format_with_decimals(amount: &BigUint, decimals: u8) -> String {
    let s = amount.to_string();
    let decimals = decimals as usize;

    if decimals == 0 {
        return s;
    }

    if s.len() <= decimals {
        let zeros = decimals - s.len();
        let mut result = String::from("0.");
        result.extend(std::iter::repeat_n('0', zeros));
        result.push_str(&s);
        let trimmed = result.trim_end_matches('0').trim_end_matches('.');
        return trimmed.to_string();
    }

    let (integer_part, decimal_part) = s.split_at(s.len() - decimals);
    let trimmed = decimal_part.trim_end_matches('0');
    if trimmed.is_empty() {
        integer_part.to_string()
    } else {
        format!("{integer_part}.{trimmed}")
    }
}

pub(crate) fn format_duration_seconds(secs: u64) -> String {
    let hours = secs / 3600;
    let minutes = (secs % 3600) / 60;
    let seconds = secs % 60;
    format!("{hours:02}:{minutes:02}:{seconds:02}")
}

pub(crate) fn coerce_unsigned_biguint_from_argument_value(val: &ArgumentValue) -> Option<BigUint> {
    match val {
        ArgumentValue::Uint(bytes)
        | ArgumentValue::Bytes(bytes)
        | ArgumentValue::FixedBytes(bytes) => Some(BigUint::from_bytes_be(bytes)),
        _ => None,
    }
}

pub(crate) fn coerce_unsigned_decimal_string_from_argument_value(
    val: &ArgumentValue,
) -> Option<String> {
    coerce_unsigned_biguint_from_argument_value(val).map(|n| n.to_string())
}

pub(crate) fn coerce_unsigned_biguint_from_typed_value(val: &serde_json::Value) -> Option<BigUint> {
    match val {
        serde_json::Value::Number(n) => n.as_u64().map(BigUint::from),
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if let Some(hex_str) = trimmed
                .strip_prefix("0x")
                .or_else(|| trimmed.strip_prefix("0X"))
            {
                let bytes = hex::decode(hex_str).ok()?;
                Some(BigUint::from_bytes_be(&bytes))
            } else if trimmed.starts_with('-') {
                None
            } else {
                trimmed.parse::<BigUint>().ok()
            }
        }
        _ => None,
    }
}

pub(crate) fn coerce_unsigned_decimal_string_from_typed_value(
    val: &serde_json::Value,
) -> Option<String> {
    coerce_unsigned_biguint_from_typed_value(val).map(|n| n.to_string())
}

pub(crate) fn parse_unsigned_biguint_from_typed_value(
    val: &serde_json::Value,
    format_name: &str,
) -> Result<BigUint, Error> {
    coerce_unsigned_biguint_from_typed_value(val)
        .ok_or_else(|| Error::Render(format!("{format_name} field must be an unsigned integer")))
}

pub(crate) fn format_unit_biguint(
    raw_val: &BigUint,
    base: &str,
    params: Option<&FormatParams>,
) -> String {
    let decimals = params.and_then(|p| p.decimals).unwrap_or(0);
    let use_prefix = params.and_then(|p| p.prefix).unwrap_or(false);

    let formatted = if decimals > 0 {
        format_with_decimals(raw_val, decimals)
    } else {
        raw_val.to_string()
    };

    if use_prefix {
        let si_formatted = apply_si_prefix(&formatted);
        format!("{si_formatted}{base}")
    } else {
        format!("{formatted}{base}")
    }
}

fn apply_si_prefix(value_str: &str) -> String {
    let n: f64 = match value_str.parse() {
        Ok(v) => v,
        Err(_) => return value_str.to_string(),
    };
    let abs = n.abs();
    let (divisor, prefix) = if abs >= 1e18 {
        (1e18, "E")
    } else if abs >= 1e15 {
        (1e15, "P")
    } else if abs >= 1e12 {
        (1e12, "T")
    } else if abs >= 1e9 {
        (1e9, "G")
    } else if abs >= 1e6 {
        (1e6, "M")
    } else if abs >= 1e3 {
        (1e3, "k")
    } else {
        return value_str.to_string();
    };
    let scaled = n / divisor;
    let formatted = format!("{:.2}", scaled);
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed}{prefix}")
}

/// Seconds before and after 1970 that render as a date. This is the range of a
/// JavaScript `Date`, which the Sourcify library uses.
const MAX_DATE_SECONDS: u64 = 8_640_000_000_000;

/// The Gregorian calendar repeats every 400 years (146,097 days).
const SECONDS_IN_400_YEARS: i64 = 146_097 * 86_400;

/// Format a Unix timestamp as `YYYY-MM-DD hh:mm:ssZ` in UTC. The year can have
/// more than four digits. Returns `None` when the timestamp is outside the range
/// of a date.
pub(crate) fn format_timestamp(timestamp: i64) -> Option<String> {
    if timestamp.unsigned_abs() > MAX_DATE_SECONDS {
        return None;
    }
    // `time` stops at the year 9999, but some callers pass a deadline in
    // milliseconds (year 58775). Read the date in the 400 years after 1970, then
    // put the other years back.
    let seconds = timestamp.rem_euclid(SECONDS_IN_400_YEARS);
    let dt = time::OffsetDateTime::from_unix_timestamp(seconds).ok()?;
    let year = i64::from(dt.year()) + 400 * timestamp.div_euclid(SECONDS_IN_400_YEARS);
    let sign = if year < 0 { "-" } else { "" };
    Some(format!(
        "{sign}{:04}-{:02}-{:02} {:02}:{:02}:{:02}Z",
        year.abs(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    ))
}

pub(crate) async fn format_blockheight_timestamp(
    data_provider: &dyn DataProvider,
    chain_id: u64,
    block_number: u64,
) -> Result<String, Error> {
    let timestamp = data_provider
        .resolve_block_timestamp(chain_id, block_number)
        .await
        .ok_or_else(|| {
            Error::Render(format!(
                "could not resolve approximate timestamp for block {} on chain {}",
                block_number, chain_id
            ))
        })?;
    i64::try_from(timestamp)
        .ok()
        .and_then(format_timestamp)
        .ok_or_else(|| {
            Error::Render(format!(
                "timestamp {timestamp} of block {block_number} is outside the range of a date"
            ))
        })
}

pub(crate) fn is_excluded_path(excluded: &[String], path: &str) -> bool {
    excluded.iter().any(|excluded_path| excluded_path == path)
}

#[derive(Debug)]
pub(crate) struct InterpolationFieldSpec<'a> {
    pub label: &'a str,
    pub path: &'a str,
    pub format: Option<&'a FieldFormat>,
    pub params: Option<&'a FormatParams>,
    pub separator: Option<&'a str>,
    /// Set when the placeholder names one element (`x.[2].y`) of an array
    /// field (`x.[].y`): the element index.
    pub element_index: Option<usize>,
}

/// Normalize a path for interpolation matching: a bare parameter name (`amount`)
/// and the `#.`-prefixed form (`#.amount`) refer to the same field.
fn normalize_interpolation_path(path: &str) -> &str {
    path.strip_prefix("#.").unwrap_or(path)
}

/// If `placeholder` names one element of the array field path `field_path`
/// (`x.[2].y` for `x.[].y`), return the element index.
fn array_element_index(field_path: &str, placeholder: &str) -> Option<usize> {
    let field_path = normalize_interpolation_path(field_path);
    let placeholder = normalize_interpolation_path(placeholder);
    let pos = field_path.find(".[]")?;
    let (base, rest) = (&field_path[..pos], &field_path[pos + 3..]);
    let after_base = placeholder.strip_prefix(base)?.strip_prefix(".[")?;
    let (index, after_index) = after_base.split_once(']')?;
    if after_index != rest || index.is_empty() || !index.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    index.parse().ok()
}

fn find_field_matching<'a>(
    fields: &'a [DisplayField],
    matcher: &dyn Fn(&str) -> Option<Option<usize>>,
) -> Option<InterpolationFieldSpec<'a>> {
    for field in fields {
        match field {
            DisplayField::Simple {
                path: Some(field_path),
                label,
                value: None,
                format,
                params,
                separator,
                ..
            } => {
                if let Some(element_index) = matcher(field_path) {
                    return Some(InterpolationFieldSpec {
                        label,
                        path: field_path,
                        format: format.as_ref(),
                        params: params.as_ref(),
                        separator: separator.as_deref(),
                        element_index,
                    });
                }
            }
            DisplayField::Group { field_group } => {
                if let Some(spec) = find_field_matching(&field_group.fields, matcher) {
                    return Some(spec);
                }
            }
            _ => {}
        }
    }

    None
}

/// Find the display field for an interpolation placeholder. An exact path
/// match wins. Otherwise a placeholder that names one element of an array
/// field (`x.[2].y` for the field `x.[].y`) matches that field.
pub(crate) fn find_interpolation_field<'a>(
    fields: &'a [DisplayField],
    path: &str,
) -> Option<InterpolationFieldSpec<'a>> {
    let wanted = normalize_interpolation_path(path);
    find_field_matching(fields, &|field_path| {
        (normalize_interpolation_path(field_path) == wanted).then_some(None)
    })
    .or_else(|| {
        find_field_matching(fields, &|field_path| {
            array_element_index(field_path, path).map(Some)
        })
    })
}

pub(crate) fn resolve_interpolation_field_spec<'a>(
    fields: &'a [DisplayField],
    excluded: &[String],
    path: &str,
) -> Result<InterpolationFieldSpec<'a>, Error> {
    if is_excluded_path(excluded, path) {
        return Err(Error::Descriptor(format!(
            "interpolatedIntent path '{}' refers to an excluded field",
            path
        )));
    }

    let field = find_interpolation_field(fields, path).ok_or_else(|| {
        Error::Descriptor(format!(
            "interpolatedIntent path '{}' does not match any display field",
            path
        ))
    })?;

    if matches!(field.format, Some(FieldFormat::Calldata)) {
        return Err(Error::Descriptor(format!(
            "interpolatedIntent path '{}' refers to non-stringable calldata field",
            path
        )));
    }

    Ok(field)
}

pub(crate) fn lookup_map_entry(
    descriptor: &Descriptor,
    map_ref: &str,
    key: &str,
) -> Option<String> {
    let map_def = descriptor.metadata.maps.get(map_ref)?;
    map_def.values.get(key).and_then(map_value_string)
}

/// Value for `key` in a map: exact key first, then a case-insensitive key (hex
/// addresses), then a key with the same integer value (`"1"` and `"0x01"`).
fn lookup_map_value<'a>(
    values: &'a HashMap<String, serde_json::Value>,
    key: &str,
) -> Option<&'a serde_json::Value> {
    if let Some(value) = values.get(key) {
        return Some(value);
    }
    if let Some((_, value)) = values.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
        return Some(value);
    }
    let key_int = UintLiteral::String(key.to_string()).to_biguint()?;
    values
        .iter()
        .find(|(k, _)| UintLiteral::String((*k).clone()).to_biguint().as_ref() == Some(&key_int))
        .map(|(_, value)| value)
}

fn map_value_string(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        serde_json::Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Resolve one map reference to its constant.
///
/// `resolve_key` reads the value at the key path as a string. Per the spec, a
/// key with no value in the map makes the descriptor invalid for the
/// transaction, so that case is an error.
pub(crate) fn resolve_map_reference(
    descriptor: &Descriptor,
    param: &str,
    reference: &MapReference,
    resolve_key: &mut dyn FnMut(&str) -> Result<Option<String>, Error>,
) -> Result<serde_json::Value, Error> {
    let invalid = |detail: String| {
        Error::Descriptor(format!(
            "map reference for parameter '{param}' ({}): {detail}",
            reference.map
        ))
    };
    let map_def = reference
        .map
        .strip_prefix(MAP_PATH_PREFIX)
        .and_then(|name| descriptor.metadata.maps.get(name))
        .ok_or_else(|| invalid("no such map in metadata.maps".to_string()))?;
    let key_path = reference
        .key_path
        .as_deref()
        .or(map_def.key_path.as_deref())
        .ok_or_else(|| invalid("no keyPath".to_string()))?;
    let key = resolve_key(key_path)?
        .ok_or_else(|| invalid(format!("keyPath '{key_path}' does not resolve")))?;
    lookup_map_value(&map_def.values, &key)
        .filter(|value| !value.is_null())
        .cloned()
        .ok_or_else(|| invalid(format!("no value for key '{key}'")))
}

/// Replace every map reference in `params` with its constant for this
/// transaction. Borrows `params` unchanged when it has no map reference.
pub(crate) fn resolve_param_maps<'p>(
    descriptor: &Descriptor,
    params: Option<&'p FormatParams>,
    resolve_key: &mut dyn FnMut(&str) -> Result<Option<String>, Error>,
) -> Result<Option<Cow<'p, FormatParams>>, Error> {
    let Some(params) = params else {
        return Ok(None);
    };
    if params.map_refs.is_empty() {
        return Ok(Some(Cow::Borrowed(params)));
    }
    let mut resolved = params.clone();
    for (param, reference) in std::mem::take(&mut resolved.map_refs) {
        let value = resolve_map_reference(descriptor, &param, &reference, resolve_key)?;
        set_constant_param(&mut resolved, &param, &value)?;
    }
    Ok(Some(Cow::Owned(resolved)))
}

/// Store a map value in the constant parameter `param`.
pub(crate) fn set_constant_param(
    params: &mut FormatParams,
    param: &str,
    value: &serde_json::Value,
) -> Result<(), Error> {
    let invalid = || {
        Error::Descriptor(format!(
            "map value {value} is not valid for parameter '{param}'"
        ))
    };
    let text = || map_value_string(value).ok_or_else(invalid);
    match param {
        "token" => params.token = Some(text()?),
        "callee" => params.callee = Some(text()?),
        "selector" => params.selector = Some(text()?),
        "spender" => params.spender = Some(text()?),
        "collection" => params.collection = Some(text()?),
        "chainId" => {
            let chain_id = UintLiteral::String(text()?)
                .to_biguint()
                .and_then(|n| u64::try_from(n).ok())
                .ok_or_else(invalid)?;
            params.chain_id = Some(chain_id);
        }
        "amount" => params.amount = Some(UintLiteral::String(text()?)),
        _ => return Err(invalid()),
    }
    Ok(())
}

/// Message shown for a `tokenAmount` at or above `threshold` when the
/// descriptor sets no `message` (ERC-7730: "defaults to "Unlimited"").
const DEFAULT_THRESHOLD_MESSAGE: &str = "Unlimited";

pub(crate) fn format_token_amount_output(
    descriptor: &Descriptor,
    raw_amount: &BigUint,
    params: Option<&FormatParams>,
    token_meta: Option<&TokenMeta>,
) -> String {
    // ERC-7730: for an unknown token, show the raw value. The threshold
    // message is shown with the ticker, so it needs the token metadata.
    let Some(meta) = token_meta else {
        return raw_amount.to_string();
    };

    if let Some(params) = params {
        if let Some(threshold_ref) = &params.threshold {
            if let Some(threshold) = resolve_metadata_constant_biguint(descriptor, threshold_ref) {
                if raw_amount >= &threshold {
                    let message = params
                        .message
                        .as_deref()
                        .unwrap_or(DEFAULT_THRESHOLD_MESSAGE);
                    return format!("{} {}", message, meta.symbol);
                }
            }
        }
    }

    let formatted = format_with_decimals(raw_amount, meta.decimals);
    format!("{formatted} {}", meta.symbol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::display::FormatParams;
    use serde_json::json;

    fn descriptor_with_metadata(metadata: serde_json::Value) -> Descriptor {
        Descriptor::from_json(
            &json!({
                "context": {
                    "contract": {
                        "deployments": []
                    }
                },
                "metadata": metadata,
                "display": {
                    "formats": {}
                }
            })
            .to_string(),
        )
        .unwrap()
    }

    #[test]
    fn test_format_with_decimals() {
        let amount = BigUint::from(1_000_000u64);
        assert_eq!(format_with_decimals(&amount, 6), "1");

        let amount = BigUint::from(1_500_000u64);
        assert_eq!(format_with_decimals(&amount, 6), "1.5");

        let amount = BigUint::from(500_000u64);
        assert_eq!(format_with_decimals(&amount, 6), "0.5");

        let amount = BigUint::from(123u64);
        assert_eq!(format_with_decimals(&amount, 6), "0.000123");

        let amount = BigUint::from(0u64);
        assert_eq!(format_with_decimals(&amount, 18), "0");
    }

    #[test]
    fn test_format_timestamp_uses_rfc3339_z_suffix() {
        assert_eq!(format_timestamp(0).unwrap(), "1970-01-01 00:00:00Z");
        let s = format_timestamp(1_700_000_000).unwrap();
        assert!(
            s.ends_with('Z') && !s.contains("UTC"),
            "expected RFC-3339 Z suffix, got {s:?}"
        );
    }

    #[test]
    fn test_format_timestamp_past_year_9999() {
        // Expected values from `new Date(seconds * 1000)` in JavaScript
        for (timestamp, expected) in [
            (-1, "1969-12-31 23:59:59Z"),
            (253_402_300_799, "9999-12-31 23:59:59Z"),
            (253_402_300_800, "10000-01-01 00:00:00Z"),
            (1_792_605_398_579, "58775-05-28 16:02:59Z"),
            (8_640_000_000_000, "275760-09-13 00:00:00Z"),
            (-8_640_000_000_000, "-271821-04-20 00:00:00Z"),
        ] {
            assert_eq!(format_timestamp(timestamp).as_deref(), Some(expected));
        }
        for timestamp in [8_640_000_000_001, -8_640_000_000_001, i64::MAX, i64::MIN] {
            assert_eq!(format_timestamp(timestamp), None);
        }
    }

    #[test]
    fn test_array_element_index() {
        assert_eq!(array_element_index("x.[].y", "x.[2].y"), Some(2));
        assert_eq!(array_element_index("#.x.[].y", "x.[0].y"), Some(0));
        assert_eq!(array_element_index("x.[]", "x.[10]"), Some(10));
        assert_eq!(array_element_index("x.[].y", "x.[2].z"), None);
        assert_eq!(array_element_index("x.[].y", "x.[-1].y"), None);
        assert_eq!(array_element_index("x.[].y", "x.[].y"), None);
        assert_eq!(array_element_index("x.y", "x.y"), None);
    }

    #[test]
    fn test_native_token_meta() {
        assert_eq!(native_token_meta(1).symbol, "ETH");
        assert_eq!(native_token_meta(137).symbol, "POL");
        assert_eq!(native_token_meta(80001).symbol, "MATIC");
        assert_eq!(native_token_meta(42220).symbol, "CELO");
        assert_eq!(native_token_meta(100).symbol, "XDAI");
        assert_eq!(native_token_meta(56).symbol, "BNB");
        assert_eq!(native_token_meta(14).symbol, "FLR");
        assert_eq!(native_token_meta(19).symbol, "SGB");
        assert_eq!(native_token_meta(u64::MAX).symbol, "ETH");
    }

    #[test]
    fn test_native_currencies_sorted_by_chain_id() {
        assert!(NATIVE_CURRENCIES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn test_chain_name() {
        assert_eq!(chain_name(1), "Ethereum Mainnet");
        assert_eq!(chain_name(137), "Polygon Mainnet");
        assert_eq!(chain_name(42161), "Arbitrum One");
        assert_eq!(chain_name(14), "Flare Mainnet");
        assert_eq!(chain_name(19), "Songbird Canary-Network");
        assert_eq!(chain_name(999), "Wanchain Testnet");
        assert_eq!(chain_name(81457), "Blast");
        assert_eq!(chain_name(59144), "Linea");
        assert_eq!(chain_name(u64::MAX), format!("Chain {}", u64::MAX));
    }

    #[test]
    fn test_chain_name_from_biguint() {
        assert_eq!(
            chain_name_from_biguint(&BigUint::from(1u8)),
            "Ethereum Mainnet"
        );
        let above_u64 = BigUint::from(u64::MAX) + 1u8;
        assert_eq!(
            chain_name_from_biguint(&above_u64),
            "Chain 18446744073709551616"
        );
    }

    #[test]
    fn test_chain_names_sorted_by_chain_id() {
        assert!(CHAIN_NAMES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn test_find_interpolation_field_recurses_into_groups() {
        let fields: Vec<DisplayField> = serde_json::from_value(json!([
            {
                "fieldGroup": {
                    "label": "Outer",
                    "fields": [
                        { "path": "amount", "label": "Amount", "format": "tokenAmount" }
                    ]
                }
            }
        ]))
        .unwrap();

        let field = find_interpolation_field(&fields, "amount").unwrap();
        assert_eq!(field.label, "Amount");
        assert_eq!(field.path, "amount");
        assert!(matches!(field.format, Some(FieldFormat::TokenAmount)));
    }

    #[test]
    fn test_format_token_amount_output_threshold_with_metadata() {
        let descriptor = descriptor_with_metadata(json!({
            "constants": {
                "max": "0x100"
            }
        }));
        let params: FormatParams = serde_json::from_value(json!({
            "threshold": "$.metadata.constants.max",
            "message": "All"
        }))
        .unwrap();
        let token_meta = TokenMeta {
            symbol: "USDC".to_string(),
            decimals: 6,
            name: "USD Coin".to_string(),
        };

        let rendered = format_token_amount_output(
            &descriptor,
            &BigUint::from(0x100u64),
            Some(&params),
            Some(&token_meta),
        );
        assert_eq!(rendered, "All USDC");
    }

    #[test]
    fn test_format_token_amount_output_threshold_default_message() {
        let descriptor = descriptor_with_metadata(json!({}));
        let params: FormatParams = serde_json::from_value(json!({
            "threshold": "0x8000000000000000000000000000000000000000000000000000000000000000"
        }))
        .unwrap();
        let token_meta = TokenMeta {
            symbol: "USDC".to_string(),
            decimals: 6,
            name: "USD Coin".to_string(),
        };
        let max = (BigUint::from(1u8) << 256usize) - BigUint::from(1u8);

        let rendered =
            format_token_amount_output(&descriptor, &max, Some(&params), Some(&token_meta));
        assert_eq!(rendered, "Unlimited USDC");

        // An unknown token shows the raw value, also at the threshold.
        let rendered = format_token_amount_output(&descriptor, &max, Some(&params), None);
        assert_eq!(rendered, max.to_string());

        // Below the threshold the amount is shown.
        let rendered = format_token_amount_output(
            &descriptor,
            &BigUint::from(1_500_000u64),
            Some(&params),
            Some(&token_meta),
        );
        assert_eq!(rendered, "1.5 USDC");
    }

    #[test]
    fn test_format_token_amount_output_threshold_unknown_token() {
        let descriptor = descriptor_with_metadata(json!({}));
        let params: FormatParams = serde_json::from_value(json!({
            "threshold": "0x100",
            "message": "All"
        }))
        .unwrap();

        let rendered =
            format_token_amount_output(&descriptor, &BigUint::from(0x100u64), Some(&params), None);
        assert_eq!(rendered, "256");
    }

    #[test]
    fn test_format_token_amount_output_without_metadata() {
        let descriptor = descriptor_with_metadata(json!({}));
        let params: FormatParams = serde_json::from_value(json!({
            "nativeCurrencyAddress": "0xEeeeeEeeeEeEeeEeEeEeeEEEeeeeEeeeeeeeEEeE"
        }))
        .unwrap();

        let rendered =
            format_token_amount_output(&descriptor, &BigUint::from(42u64), Some(&params), None);
        assert_eq!(rendered, "42");
    }

    #[test]
    fn test_unsigned_numeric_coercion_from_argument_value() {
        assert_eq!(
            coerce_unsigned_decimal_string_from_argument_value(&ArgumentValue::Bytes(vec![
                0x01, 0xf4
            ]))
            .as_deref(),
            Some("500")
        );
        assert_eq!(
            coerce_unsigned_decimal_string_from_argument_value(&ArgumentValue::Int(vec![0x01])),
            None
        );
    }

    #[test]
    fn test_unsigned_numeric_coercion_from_typed_value() {
        assert_eq!(
            coerce_unsigned_decimal_string_from_typed_value(&json!("0x01f4")).as_deref(),
            Some("500")
        );
        assert_eq!(
            coerce_unsigned_decimal_string_from_typed_value(&json!("500")).as_deref(),
            Some("500")
        );
        assert_eq!(
            coerce_unsigned_decimal_string_from_typed_value(&json!(500)).as_deref(),
            Some("500")
        );
        assert_eq!(
            parse_unsigned_biguint_from_typed_value(&json!("not-a-number"), "amount")
                .unwrap_err()
                .to_string(),
            "render error: amount field must be an unsigned integer"
        );
    }

    #[test]
    fn test_lookup_map_entry() {
        let descriptor = descriptor_with_metadata(json!({
            "maps": {
                "orderTypes": {
                    "entries": {
                        "1": "Market"
                    }
                }
            }
        }));

        assert_eq!(
            lookup_map_entry(&descriptor, "orderTypes", "1").as_deref(),
            Some("Market")
        );
        assert_eq!(lookup_map_entry(&descriptor, "orderTypes", "2"), None);
    }

    #[test]
    fn test_resolve_interpolation_field_spec_rejects_excluded_and_calldata() {
        let excluded = vec!["amount".to_string()];
        let fields: Vec<DisplayField> = serde_json::from_value(json!([
            { "path": "amount", "label": "Amount" },
            { "path": "data", "label": "Data", "format": "calldata" }
        ]))
        .unwrap();

        let excluded_err =
            resolve_interpolation_field_spec(&fields, &excluded, "amount").unwrap_err();
        assert!(excluded_err
            .to_string()
            .contains("interpolatedIntent path 'amount' refers to an excluded field"));

        let calldata_err =
            resolve_interpolation_field_spec(&fields, &Vec::new(), "data").unwrap_err();
        assert!(calldata_err
            .to_string()
            .contains("interpolatedIntent path 'data' refers to non-stringable calldata field"));
    }

    #[test]
    fn test_resolve_metadata_constant_biguint_supports_literal_and_constant() {
        let descriptor = descriptor_with_metadata(json!({
            "constants": {
                "max": "0x100"
            }
        }));

        assert_eq!(
            resolve_metadata_constant_biguint(&descriptor, "$.metadata.constants.max"),
            Some(BigUint::from(0x100u64))
        );
        assert_eq!(
            resolve_metadata_constant_biguint(&descriptor, "0x20"),
            Some(BigUint::from(0x20u64))
        );
    }
}
