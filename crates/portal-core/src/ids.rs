//! ARM resource id helpers. Ids are compared case-insensitively, stored lower-cased.
use crate::{Error, Result};

/// `/subscriptions/{sub}/resourceGroups/{rg}/providers/{ns}/{type}/{name}`
pub fn resource_id(sub: &str, rg: &str, rtype: &str, name: &str) -> String {
    format!("/subscriptions/{sub}/resourceGroups/{rg}/providers/{rtype}/{name}")
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedId {
    pub subscription: String,
    pub resource_group: String,
    pub rtype: String,
    pub name: String,
}

pub fn parse_resource_id(id: &str) -> Result<ParsedId> {
    let p: Vec<&str> = id.trim_matches('/').split('/').collect();
    if p.len() == 8
        && p[0].eq_ignore_ascii_case("subscriptions")
        && p[2].eq_ignore_ascii_case("resourceGroups")
        && p[4].eq_ignore_ascii_case("providers")
    {
        Ok(ParsedId {
            subscription: p[1].into(),
            resource_group: p[3].into(),
            rtype: format!("{}/{}", p[5], p[6]),
            name: p[7].into(),
        })
    } else {
        Err(Error::Invalid(format!("bad resource id: {id}")))
    }
}

/// Azure-style resource name check (letters, digits, '-', 1..=63).
pub fn validate_name(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 63
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        && !name.starts_with('-');
    if ok {
        Ok(())
    } else {
        Err(Error::Invalid(format!(
            "invalid name '{name}': use 1-63 letters, digits, '-' or '_'"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip() {
        let id = resource_id("s", "rg", "Microsoft.Cache/redis", "r1");
        let p = parse_resource_id(&id).unwrap();
        assert_eq!(p.rtype, "Microsoft.Cache/redis");
        assert_eq!(p.name, "r1");
        assert!(parse_resource_id("/subscriptions/x").is_err());
    }
    #[test]
    fn names() {
        assert!(validate_name("ok-1").is_ok());
        assert!(validate_name("bad name").is_err());
        assert!(validate_name("").is_err());
    }
}
